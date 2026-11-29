#!/usr/bin/env python3
"""Export Letta agent conversation history to per-day Markdown for QMD.

Sources (set in a JSON config, see history-sources.json):
  - "archive": a JSON array of Letta messages (e.g. the cloud-era
    messages-full.json from `letta messages list`). Read once, frozen.
  - "agent_id": a live agent. Conversations are listed through the
    `letta messages list` CLI, which returns the same message schema for
    cloud and local agents, so this script never parses Letta's internal
    transcript files.

Output: <out_dir>/<label>/<YYYY-MM-DD>--<conversation>.md with YAML
frontmatter (date, agent, conversation, counts). Files are only rewritten
when their content changes, so `qmd update/embed` only reprocesses new days.

Stdlib only. Usage:
  letta-history-export.py --config ~/.letta/search/history-sources.json
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from collections import OrderedDict
from datetime import datetime, timezone
from pathlib import Path

try:
    from zoneinfo import ZoneInfo
except ImportError:  # pragma: no cover
    ZoneInfo = None  # type: ignore

REMINDER_RE = re.compile(r"<system-reminder>.*?</system-reminder>", re.S)
SCHEDULED_RE = re.compile(r'Scheduled task "([^"]+)" is firing')
PAGE_SIZE = 500
MAX_TOOL_LINE = 240


def expand(path: str) -> Path:
    return Path(os.path.expanduser(os.path.expandvars(path)))


def parse_date(value: str | None) -> datetime | None:
    if not value:
        return None
    try:
        return datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None


def content_text(content) -> str:
    """Letta content is either a string or a list of {type, text} parts."""
    if content is None:
        return ""
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        parts = []
        for part in content:
            if isinstance(part, dict):
                if part.get("type") == "text" and isinstance(part.get("text"), str):
                    parts.append(part["text"])
                elif part.get("type") in ("image", "image_url"):
                    parts.append("[image]")
            elif isinstance(part, str):
                parts.append(part)
        return "\n\n".join(parts)
    return str(content)


def _tag_value(text: str, tag: str) -> str:
    match = re.search(rf"<{tag}>(.*?)</{tag}>", text, re.S)
    return " ".join(match.group(1).split()) if match else ""


def clean_user_text(text: str) -> tuple[str, str | None]:
    """Strip harness reminders and collapse harness-injected "user" turns.

    The harness delivers several things in the user role that the human never
    wrote: scheduled-task prompts, loaded skill bodies, background-task
    notifications and system alerts. Those become one-line events so search
    results never attribute them to the user.

    Returns (text, kind); kind is None for genuine user text.
    """
    text = REMINDER_RE.sub("", text).strip()
    match = SCHEDULED_RE.search(text)
    if match:
        prompt = text.split("Prompt:", 1)[1].strip() if "Prompt:" in text else ""
        first = prompt.splitlines()[0].strip() if prompt else ""
        detail = "" if (not first or first.startswith("<")) else " " + first[:160]
        return f'Scheduled task "{match.group(1)}" fired.{detail}', "scheduled"
    if text.startswith("<heartbeat>"):
        return "Heartbeat fired.", "heartbeat"
    skill = re.match(r'<skill_content name="([^"]+)"', text)
    if skill:
        return f"Loaded skill: {skill.group(1)}.", "skill"
    if text.startswith("<task-notification>"):
        summary = _tag_value(text, "summary") or "background task finished"
        status = _tag_value(text, "status")
        return f"Background task {status or 'update'}: {summary[:200]}", "task"
    if text.startswith("<system-alert>"):
        return f"System alert: {_tag_value(text, 'system-alert')[:200]}", "alert"
    # Any other message that is a single harness XML envelope.
    envelope = re.fullmatch(r"<([a-z][a-z0-9_-]*)\b[^>]*>.*</\1>", text, re.S)
    if envelope:
        return f"Harness message ({envelope.group(1)}).", "harness"
    return text, None


def tool_calls_of(msg: dict) -> list[dict]:
    calls = msg.get("tool_calls")
    if isinstance(calls, list) and calls:
        return [c for c in calls if isinstance(c, dict)]
    call = msg.get("tool_call")
    return [call] if isinstance(call, dict) else []


def describe_tool_call(call: dict) -> str:
    name = call.get("name") or "tool"
    raw = call.get("arguments")
    detail = ""
    try:
        args = json.loads(raw) if isinstance(raw, str) else (raw or {})
    except (TypeError, ValueError):
        args = {}
    if isinstance(args, dict):
        for key in ("description", "query", "cmd", "command", "file_path", "path", "url", "prompt"):
            value = args.get(key)
            if isinstance(value, str) and value.strip():
                detail = value.strip().replace("\n", " ")
                break
    if re.search(r"\bqmd\s+(query|search|vsearch|get|multi-get)\b|\bmessages\s+search\b", detail):
        detail = "(searched conversation history)"  # avoid indexing old queries as content
    if len(detail) > MAX_TOOL_LINE:
        detail = detail[: MAX_TOOL_LINE - 1] + "…"
    return f"`{name}`" + (f" — {detail}" if detail else "")


class Renderer:
    def __init__(self, agent_name: str, user_name: str, tz, include_reasoning: bool):
        self.agent_name = agent_name
        self.user_name = user_name
        self.tz = tz
        self.include_reasoning = include_reasoning

    def local_time(self, msg: dict) -> datetime | None:
        dt = parse_date(msg.get("date") or msg.get("created_at"))
        if dt is None:
            return None
        if dt.tzinfo is None:
            dt = dt.replace(tzinfo=timezone.utc)
        return dt.astimezone(self.tz) if self.tz else dt

    def render(self, msg: dict) -> tuple[str, str] | None:
        """Return (role_key, markdown_block) or None to skip."""
        kind = msg.get("message_type")
        when = self.local_time(msg)
        stamp = when.strftime("%H:%M") if when else "--:--"
        if kind == "user_message":
            text, special = clean_user_text(content_text(msg.get("content")))
            if not text:
                return None
            if special:
                return "event", f"*{stamp} · {text}*"
            return "user", f"### {stamp} · {self.user_name}\n\n{text}"
        if kind == "assistant_message":
            text = content_text(msg.get("content")).strip()
            if not text:
                return None
            return "agent", f"### {stamp} · {self.agent_name}\n\n{text}"
        if kind == "reasoning_message" and self.include_reasoning:
            text = (msg.get("reasoning") or "").strip()
            if not text:
                return None
            quoted = "\n".join("> " + line for line in text.splitlines())
            return "reasoning", f"*{stamp} · {self.agent_name}, thinking:*\n\n{quoted}"
        if kind in ("approval_request_message", "tool_call_message"):
            calls = tool_calls_of(msg)
            if not calls:
                return None
            lines = "\n".join(f"- {describe_tool_call(c)}" for c in calls)
            return "tool", f"*{stamp} · {self.agent_name} used tools:*\n\n{lines}"
        if kind == "summary_message":
            text = (msg.get("summary") or content_text(msg.get("content"))).strip()
            if not text:
                return None
            return "summary", f"#### {stamp} · Context compaction summary\n\n{text}"
        # system_message, tool returns, approval responses: not useful for recall.
        return None


def run_letta(letta_bin: str, backend: str | None, args: list[str],
              home: Path | None = None) -> list:
    cmd = [letta_bin]
    if backend:
        cmd += ["--backend", backend]
    cmd += args
    env = dict(os.environ, DISABLE_AUTOUPDATER="1")
    if home:
        # The CLI finds its local-backend state under $HOME/.letta; the
        # household state lives at /persist/letta-household, which is not
        # the service user's home.
        env["HOME"] = str(home)
    proc = subprocess.run(cmd, capture_output=True, text=True, env=env, timeout=600)
    if proc.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed: {proc.stderr.strip()[:500]}")
    out = proc.stdout.strip()
    start = out.find("[")
    if start == -1:
        raise RuntimeError(f"unexpected output from {' '.join(cmd)}: {out[:300]}")
    return json.loads(out[start:])


def fetch_conversation(letta_bin, backend, agent_id, conversation_id,
                       home: Path | None = None) -> list:
    messages: list = []
    after = None
    seen: set = set()
    while True:
        args = ["messages", "list", "--agent", agent_id, "--conversation",
                conversation_id, "--order", "asc", "--limit", str(PAGE_SIZE)]
        if after:
            args += ["--after", after]
        page = run_letta(letta_bin, backend, args, home=home)
        fresh = [m for m in page if isinstance(m, dict) and m.get("id") not in seen]
        for m in fresh:
            seen.add(m.get("id"))
        messages.extend(fresh)
        if len(page) < PAGE_SIZE or not fresh:
            return messages
        after = fresh[-1].get("id")


def local_conversations(storage_dir: Path, agent_id: str) -> list[str]:
    """Conversation ids for a local-backend agent, from conversation.json files."""
    root = storage_dir / "conversations"
    found = []
    if not root.is_dir():
        return found
    for entry in sorted(root.iterdir()):
        record = entry / "conversation.json"
        if not record.is_file():
            continue
        try:
            data = json.loads(record.read_text())
        except (OSError, ValueError):
            continue
        # A conversation directory with conversation.json but no messages.jsonl is a
        # stub (created by a spawn that never spoke). Walking it costs a full 600 s
        # CLI timeout and, once one stub is in the list, the whole source raises and
        # nothing after it is exported — so the index silently stops growing.
        if data.get("agent_id") == agent_id and data.get("id") and (entry / "messages.jsonl").is_file():
            found.append(data["id"])
    # The default conversation's key is "default:<agent>", id "default".
    return found


def slug(value: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", value).strip("-")[:80] or "conversation"


def write_if_changed(path: Path, text: str) -> bool:
    if path.exists() and path.read_text(encoding="utf-8") == text:
        return False
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".md.tmp")
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(path)
    return True


def export_messages(messages, *, source_cfg, renderer, out_dir: Path, conversation: str, source: str):
    days: "OrderedDict[str, list]" = OrderedDict()
    for msg in messages:
        rendered = renderer.render(msg)
        if not rendered:
            continue
        when = renderer.local_time(msg)
        day = when.strftime("%Y-%m-%d") if when else "undated"
        days.setdefault(day, []).append((rendered, when))
    written = 0
    paths = []
    label = source_cfg["label"]
    for day, items in days.items():
        counts = {"user": 0, "agent": 0}
        for (role, _), _ in items:
            if role in counts:
                counts[role] += 1
        if counts["user"] == 0 and counts["agent"] == 0:
            continue  # only tool noise / events that day
        times = [w for _, w in items if w]
        title = f"{renderer.agent_name} — {day} ({conversation})"
        front = [
            "---",
            f"title: {json.dumps(title, ensure_ascii=False)}",
            f"date: {day}",
            f"agent: {json.dumps(renderer.agent_name, ensure_ascii=False)}",
            f"agent_id: {json.dumps(source_cfg.get('agent_id') or source_cfg.get('archive_agent_id') or '')}",
            f"conversation: {json.dumps(conversation)}",
            f"source: {source}",
            f"user_messages: {counts['user']}",
            f"agent_messages: {counts['agent']}",
        ]
        if times:
            front.append(f"first_message: {times[0].isoformat(timespec='minutes')}")
            front.append(f"last_message: {times[-1].isoformat(timespec='minutes')}")
        front.append("---")
        body = "\n\n".join(block for (_, block), _ in items)
        text = "\n".join(front) + f"\n\n# {title}\n\n" + body + "\n"
        path = out_dir / slug(label) / f"{day}--{slug(conversation)}.md"
        paths.append(path)
        if write_if_changed(path, text):
            written += 1
    return written, paths


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--config", required=True, help="path to history-sources.json")
    parser.add_argument("--dry-run", action="store_true", help="report what would be written")
    args = parser.parse_args()

    config = json.loads(expand(args.config).read_text())
    out_dir = expand(config.get("out_dir", "~/.letta/search/history"))
    tz_name = config.get("timezone", "UTC")
    tz = ZoneInfo(tz_name) if ZoneInfo else timezone.utc
    letta_bin = config.get("letta_bin", "letta")
    letta_home = expand(config.get("letta_home", "")) or None
    storage_dir = expand(os.environ.get("LETTA_LOCAL_BACKEND_DIR") or config.get(
        "local_backend_dir", "~/.letta/lc-local-backend"))
    user_name = config.get("user_name", "User")

    if args.dry_run:
        out_dir = Path(os.environ.get("TMPDIR", "/tmp")) / "letta-history-dry-run"

    total_written = 0
    all_paths: list[Path] = []
    failures = 0
    for source_cfg in config.get("sources", []):
        if source_cfg.get("enabled", True) is False:
            continue
        renderer = Renderer(source_cfg.get("name", source_cfg["label"]), user_name, tz,
                            bool(source_cfg.get("include_reasoning", config.get("include_reasoning", False))))
        try:
            if "archive" in source_cfg:
                messages = json.loads(expand(source_cfg["archive"]).read_text())
                conv = source_cfg.get("conversation", "default")
                w, paths = export_messages(messages, source_cfg=source_cfg, renderer=renderer,
                                           out_dir=out_dir, conversation=conv, source="archive")
            else:
                agent_id = source_cfg["agent_id"]
                backend = source_cfg.get("backend") or ("local" if agent_id.startswith("agent-local-") else "cloud")
                if source_cfg.get("conversations"):
                    conversations = list(source_cfg["conversations"])
                elif backend == "local":
                    conversations = local_conversations(storage_dir, agent_id)
                else:
                    conversations = ["default"]
                w, paths = 0, []
                for conv in conversations:
                    messages = fetch_conversation(letta_bin, backend, agent_id,
                                                  conv, home=letta_home)
                    cw, cp = export_messages(messages, source_cfg=source_cfg, renderer=renderer,
                                             out_dir=out_dir, conversation=conv, source=f"letta-{backend}")
                    w += cw
                    paths += cp
            total_written += w
            all_paths += paths
            print(f"[{source_cfg['label']}] {len(paths)} day files, {w} changed", file=sys.stderr)
        except Exception as exc:  # keep other sources going
            failures += 1
            print(f"[{source_cfg.get('label', '?')}] FAILED: {exc}", file=sys.stderr)

    print(json.dumps({"out_dir": str(out_dir), "files": len(all_paths),
                      "changed": total_written, "failed_sources": failures}))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
