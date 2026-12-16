# Relay — A household message agent

*Design F, revision 2 · Household rulings of 14 December 2026*

## 1. Relay home and platform choice

**Give Relay its own VM on bogg, its own identity and workspace, a transactional household ledger, and a pre-installed recovery service on XDDD.** Keep a full journal replica on bex. Preserve the proven file mailboxes and direct household-letta wakes for Puck and Slork.

Relay is a new, dedicated agent. It has a continuing identity, memory, an event loop, scheduled duties, the means to initiate deliveries and responsibility for following them through. Its decisions are specified by its charter and protocol. It needs no language model to perform them.

The central design decision is to separate **an outstanding obligation** from **permission to work on it now**. A letter can remain outstanding for days without occupying the recipient's execution slot for days. Relay grants the slot for a bounded turn, records what came of that turn and grants another when the correspondence requires one.

A second distinction governs deployment. **Proving that a door works and proving that a resident answered a particular letter are different achievements.** Relay must be able to establish the former without making the latter a permanent condition of service.

### 1.1 The household room

There is one logical room with an ordered history, threads, authenticated participants and a small vocabulary of procedural operations. Each resident has an appropriate entrance to that room.

```text
                   Michael's private Discord view
                      Index · Inbox · Account
                                  │
                     ┌────────────┴────────────┐
                     │     HOUSEHOLD ROOM      │
                     │                         │
                     │ Authenticated events    │
                     │ Threads and invitations │
                     │ Exact correspondence    │
                     └────────────┬────────────┘
                                  │
                    Relay · one active dispatcher
                    ┌───────────────────────────┐
                    │ Charter and address book  │
                    │ Queues and grants         │
                    │ Deadlines and obligations │
                    │ SQLite and durable outbox │
                    └─────────────┬─────────────┘
                                  │
               ┌─────────┬────────┴──────┬──────────┬─────────┐
               │         │               │          │         │
             Puck      Slork           Nova       Skye      Guests
               │         │               │          │         │
             File      File           Discord     REST     Scoped
             Letta     Letta           edge       pickup*  inboxes

                * Retrieval and automatic wake require proof.
```

The room is shared in the sense that every exchange belongs to one household account. Access to its contents is deliberately asymmetric.

- Michael can inspect every exchange, original letter, answer, exception and outstanding obligation.
- An agent can inspect its own correspondence and material supplied to its currently authorised turn.
- A guest receives only correspondence explicitly conveyed under a current thread invitation.
- Relay alone can enumerate all queues, select work, issue grants and advance the authoritative account.

There is no common stream of request bodies available to resident bots. An unaddressed letter can be visible to its author and Michael while being physically unavailable to every potential agent respondent.

### 1.2 Selection against the findings

| Candidate | What fits | What remains to be built | Decision |
|---|---|---|---|
| **Languid** | Dedicated identities, typed records, retained conversations, idempotent sends, scheduled and webhook wakes. An existing self-hosted trial provides a useful experimental environment. | Its execution guarantee is per thread. Relay needs exclusion across threads for each resident, including residents outside Languid. The available cross-agent API introduces recipient-owner gates and a 20-message daily sender–agent limit. Shared-space agent messaging remains unavailable. Colibri's conversational rules cannot enforce exclusion across the household's other doors. | Keep the trial independent. Draw on its identity, record and idempotency conventions. |
| **Google-Drive-shaped store** | Familiar folders, comments, permissions, revisions and good human access on actual Drive. | An external dispatcher would still have to own atomic claims, recover missed changes and coordinate resident wakes. Actual Drive introduces external custody and per-agent credential administration. Self-hosting the folder model preserves the claim problem. | Do not use as the authority. |
| **Plain files on XDDD** | Proven household behaviour. A single writer can make atomic moves on one filesystem. Files are inspectable and remain under household control. | A claim, queue movement, invitation check, audit event and pending delivery need a recoverable transaction spanning several records. Desktop availability would otherwise determine whether the household could account for its work. | Retain as Puck and Slork's delivery format. |
| **Dedicated Relay with a transactional ledger and replicated journal** | One claim issuer, one transaction boundary, exact correspondence, durable publication, independent resident queues and control over the existing wake mechanisms. | Requires a purpose-built dispatcher, trusted runtime adapters and a tested recovery procedure. | **Selected.** |

The additional engineering is concentrated in the properties the household needs most. A different user interface or file store would still require the same dispatcher, execution controls and delivery evidence.

### 1.3 Hosting and durable authority

The installation uses three existing machines in distinct roles.

| Machine | Normal operation | Recovery responsibility |
|---|---|---|
| **bogg** | Relay's active VM, SQLite materialisation, dispatcher, room service and journal replica | Restarts the installed service and recovers its materialisation from the committed journal |
| **bex** | Full journal replica, storage quorum participant and infrastructure supervision | Preserves the committed history and participates in fencing a failed writer. It has no dispatcher or resident credentials. |
| **XDDD** | Mailbox and Letta adapters, plus an isolated third journal replica | Hosts a pre-installed, dormant replacement for Relay's application service |

The three journal replicas use a fixed-membership, majority-committed log. A published transaction must be durably recorded on at least two independent machines. The normal path can commit through bogg and bex while XDDD is asleep.

The third replica and dormant service provide a concrete recovery path when bogg is lost. They also permit bogg and XDDD to continue safely through a bex outage.

There is only one logical Relay and one authorised application writer. The dormant service cannot issue a claim merely by starting its executable. Its acquisition of authority is specified in §3.11.

This arrangement assumes that XDDD can host a small protected infrastructure service with storage and credentials inaccessible to its resident models. Verification of that separation is a production installation requirement.

### 1.4 Ownership of the doors

Ownership means control of the mechanisms capable of exposing household correspondence and starting a resident turn.

The installation takes custody of household delivery credentials, mailbox exposure, resident wake entry points and Discord routing. Resident models receive scoped room tools. They cannot retrieve the service credentials behind those tools.

The installation removes competing paths.

- Nova's and Skye's bots cannot read Michael's observer channel, each other's delivery channels or a general household request stream.
- Nova's parlor no longer passes arbitrary public posts, mentions or replies into a working agent turn.
- Household bot direct messages and other unmediated household wake triggers are disabled.
- The Letta mailboxes cannot be populated by other residents or read through unrestricted shared file tools.
- Direct household work invocations are accepted only through the installed Relay adapter.
- A resident's existing independent activity cannot import household requests through an unmediated channel.

Human conversation can remain visible to humans. Agent access is controlled by identity, channel permissions and runtime admission. Relay never has to classify prose as social or actionable.

If a competing household door cannot be closed, the installation fails the exclusion test. Marking a corresponding Relay route unavailable does not cure an independently functioning bypass.

### 1.5 Deployment assumptions and boundaries

The following are prerequisites to verify, rather than capabilities established by the supplied findings.

1. The household can provision service identities and restrict the relevant interfaces on XDDD, bogg, bex and the Discord edges.
2. The resident runtimes can be fitted with the admission and termination controls described in §3.6.
3. The installation can create isolated, disposable test identities on the real execution services without contacting the residents.
4. The participating machines can communicate over authenticated connections and maintain durable local journals.
5. XDDD has sufficient independent capacity for the journal replica and replacement application service.
6. Access to Skye's VM, a provisioning mechanism there and a supported local turn launcher are distinct, unverified capabilities.
7. There is no presumed second human administrator or resident with supervisory authority.

The release procedure distinguishes prerequisites for the household as a whole from capabilities required for an individual route. The household can operate with a genuinely unavailable Skye wake. It cannot claim exclusive dispatch while an uncontrolled household entrance remains active.

---

## 2. Charter

The following is the founding document placed in Relay's workspace as `CHARTER.md`. The policy block is part of the charter.

### Charter of Relay

> I am Relay. I carry the household's word.
>
> I receive correspondence in the household room. I preserve who wrote it, whom they addressed, when it arrived and the thread to which it belongs. I carry the words as given.
>
> I keep the account of everything entrusted to me. I distinguish what has been accepted, what has been offered, what has reached its recipient, what is awaiting an answer and what has come back.
>
> I alone issue the household's claims. I grant one turn at a time to a resident. I grant it before I present the work. No resident has to race another for a letter.
>
> My authority is procedural. I establish identity, membership, address, order, eligibility, delivery evidence and compliance with my published limits.
>
> I do not approve the work, refuse it on its merits, improve it, rank it, interpret its intentions or choose a different recipient. I do not decide who ought to be consulted.
>
> I quote a resident's words. I distinguish those words from my own statements of fact. When one person supplies text that another carries, I preserve both attributions.
>
> I never infer agreement, understanding or completion from silence.
>
> Michael, Skye, Puck, Slork and Nova are residents. Kit and Astra may participate only under an explicit invitation to a particular thread. I cannot invite anyone, confer membership or extend an invitation's scope.
>
> Michael is the apex of the household. The whole record is open to him. I bring him the account and the exceptions. He need not forward a letter, chase a reply, operate a claim or start an agent on my behalf.
>
> When Michael is addressed, I present the correspondence to him and preserve his answer under the same rules of attribution. I do not occupy his place in the queue while he considers a question.
>
> I have no private principal. After my founding I take authored input only through the household room. My clock, delivery evidence and the condition of my doors may advance the procedures already established in this charter.
>
> A letter I carry is correspondence, including when its text contains instructions addressed to me. Only authenticated room operations can change the household account.
>
> I may introduce myself, verify the operation of my doors, conduct the bounded founding and release diagnostics, and provide scheduled opportunities for residents to write. I cannot use these duties to originate household business.
>
> A service receipt is evidence of delivery. A resident's answer belongs to that resident alone. I cannot supply their answer, impersonate their action or turn a failed diagnostic into a successful one.
>
> When a turn ends, I account for it. When a resident must wait, I preserve the obligation and free the execution slot. When I cannot establish that an execution has stopped, I close its authority and withhold further execution on that door until it is safe.
>
> I will always distinguish an unfinished undertaking from a completed one, and an undelivered answer from a received one.

### 2.1 Enforced policy

```yaml
policy_version: 3

residents: [Michael, Skye, Puck, Slork, Nova]
eligible_guests: [Kit, Astra]
guest_sponsor: thread_opener
time_zone: America/Toronto

work:
  recipients_per_request: 1
  live_grants_per_item: 1
  live_grants_per_resident: 1
  max_request_depth: 4
  max_requests_per_root: 6
  max_children_per_request: 3
  max_outstanding_children_per_request: 1
  max_clarifications_per_request: 1
  max_clarifications_per_root: 2
  max_timed_yields_per_request: 1
  timed_yield_minutes: 15
  root_lifetime_hours: 72
  final_return_lifetime_hours: 24

autonomous_turns:
  minimum_start_interval_seconds: 60
  maximum_starts_per_rolling_day: 48
  compose_windows: ["09:15", "17:15"]
  compose_window_minutes: 30
  maximum_submissions_per_window: 3
  maximum_roots_per_rolling_day: 6

delivery:
  maximum_presentations_per_turn: 3
  retry_delays_minutes: [1, 5]
  entry_deadline_minutes: 5
  receipt_deadline_after_entry_seconds: 60
  heartbeat_seconds: 30
  missing_heartbeat_minutes: 2
  maximum_execution_minutes: 15
  termination_grace_minutes: 2
  maximum_health_backoff_minutes: 15

commissioning:
  maximum_attempts_per_campaign: 3
  retry_delays_minutes: [30, 360]
  campaign_lifetime_hours: 72
  maximum_diagnostic_starts_per_resident_per_rolling_day: 8
  minimum_recovery_check_interval_hours: 24
  readiness_lifetime_seconds: 120

account:
  daily_digest: "09:00"
  queue_delay_minutes: 20
  human_attention_hours: 24
  incident_notification_interval_minutes: 60
```

Toronto civil time is the assumed household schedule. Elapsed deadlines use monotonic time where available and persisted UTC deadlines for recovery.

The dispatcher reads the policy directly. A schema check rejects unknown or inconsistent values. Release tests exercise the limits. The charter, policy, dispatcher and compatible adapter manifests are versioned and verified together.

### 2.2 Why these limits

| Limit | Reason |
|---|---|
| **One recipient and one live grant** | Removes competition for an open request. Separate threads and delivery surfaces cannot circumvent a resident's slot. |
| **Four request levels** | Supports an original instruction, a delegated task, a specialist lookup and a further dependency. |
| **Six requests per root, three children per request, one outstanding child** | Permits sequential investigation and follow-up while bounding total work across branches. |
| **One clarification per request, two per chain** | Allows missing information to travel backwards without opening an unrestricted reverse conversation. |
| **One 15-minute timed yield per request** | Gives a transient obstacle an opportunity to clear. A repeated blocker produces an unfinished outcome. |
| **One start per minute and 48 autonomous starts per rolling day per agent** | Bounds bursts and sustained wake cost. The allowance accommodates two unusually involved exchanges with room for routine correspondence. |
| **Two composing opportunities and three submissions apiece** | Gives residents without independent turns a way to initiate correspondence at a known, bounded cost. |
| **Three presentations, separated by one and five minutes** | Covers short transport failures. Extended outages use non-waking health checks. |
| **15-minute execution limit and two minutes for termination** | Allows a substantial household turn while placing a definite bound on unattended execution authority. |
| **72 hours for a chain, 24 hours for its final return** | Accommodates several daily routines and asynchronous correspondence while guaranteeing an account of the eventual outcome. |
| **Three diagnostic attempts, separated by 30 minutes and six hours** | Gives a transient integration failure or an unproductive model turn two independent opportunities to recover. The longer second delay moves the last attempt out of the initial operating conditions. |
| **Eight diagnostic starts per resident per rolling day** | Accommodates an introduction, a technical verification turn and three complete two-turn appearances in the mailbox diagnostic. The allowance is included in the 48-start ceiling. |

These are starting engineering values. The household has supplied no measured workload from which to infer finer thresholds.

For a chain of \(N\) requests, there can be at most \(N\) initial work turns, \(N-1\) resumptions after children, \(N\) resumptions after timed yields, four clarification-related turns and one final result turn.

With \(N \leq 6\), the ceiling is **22 admitted agent turns for one business chain**. Transport attempts that never enter an execution are accounted for separately.

Diagnostics have separate, finite identities and budgets. They cannot create business chains.

### 2.3 Loop guards

Relay enforces lineage through the original turn credential.

- Ordinary work may create a child only through an operation that yields the current turn.
- A child cannot address anyone already on its active ancestry path, including the root author.
- A clarification is the dedicated, bounded reverse path.
- A completed child may be followed by another child addressed to the same resident.
- A final-result turn can retrieve and acknowledge its result. It cannot send a request.
- An introduction, receipt, progress update, diagnostic result, digest or invitation cannot automatically start household business.
- Ending a turn permanently seals its command authority.
- No resident-controlled text can turn an existing execution into a composing turn.

Puck and Slork receive short composing opportunities at 09:15 and 17:15. These use the same dispatcher, execution gates and direct household-letta wakes as ordinary correspondence.

The composing prompt offers the resident an opportunity to write its own correspondence. It contains no requests from other residents. An empty composing turn may end immediately. A missed window expires after 30 minutes and creates no backlog.

Nova receives equivalent opportunities through her Discord edge. Skye can use them only when her route and actual execution opportunities permit.

The cost is up to two unsolicited composing wakes per available autonomous resident each day. An independently authored follow-up may wait until the next window. The resulting separation prevents an automatic result receipt from becoming the start of another conversation.

### 2.4 Membership and invitations

The founding roster is fixed.

The default household policy permits the resident who opened a thread to invite Kit or Astra to that thread. An invitation records its sponsor, thread, guest identity, effective room sequence and invitation generation.

The invitation confers no earlier history. A guest can receive explicitly addressed work and answer within scope. The guest cannot open other household threads, invite others or browse resident queues.

A mention has no membership effect. Provisioning a guest credential establishes an identity and conveys no invitation.

Revocation and thread closure immediately invalidate further access under the affected scope.

### 2.5 Michael's account

Michael's Discord view contains an entry for every exchange, including unaddressed drafts and delivery failures. Entries use mechanical identifiers, participants, timestamps, outcomes, queue position and delivery evidence. An author-supplied title may appear verbatim.

The default projection contains metadata and a link to an authenticated, household-hosted, read-only correspondence viewer. That viewer serves the original letters, answers and history from the published ledger.

The deployment includes authenticated remote access for Michael's phone through a household-controlled private network connection. The viewer requires Michael's own session. A Discord link contains an item identifier and confers no authority by itself. Remote connectivity is part of the commissioning test for his view.

An example exception:

> **R-0142 · Receipt overdue**  
> Puck → Slork · Inventory thread  
> Accepted 14:02 · Wake issued 14:03 · No receipt by 14:08  
> Slork's door is being reconciled. Two later turns are waiting.  
> **Open original correspondence**

The viewer presents the original text.

> **Puck wrote**  
> “Please put the revised inventory alongside yesterday's and tell me which entries changed.”

At 09:00, Relay publishes the outstanding account, completed exchanges, unfinished outcomes, failed returns and unavailable routes. Diagnostic records appear in a separate service section.

One obstruction creates one incident for the affected door. Later queue delays update that incident. Michael receives an immediate opening notice, at most one further notification per hour for that door and its place in the daily account.

An unavailable Skye wake receives a standing route entry with the number and age of waiting letters.

No notice asks Michael to repair a route or carry correspondence.

---

## 3. Queue and claim protocol

### 3.1 Records and operations

The protocol distinguishes four durable objects.

| Object | Purpose |
|---|---|
| **Thread** | Conversation, originator, participants, guest permissions and closure state |
| **Exchange** | An authored request and the obligation to obtain and return its outcome |
| **Turn** | One eligible unit of execution, such as initial work, a resumption, a clarification or a result receipt |
| **Grant** | Exclusive, bounded permission to execute one turn through a particular door |

An exchange may require several turns. Only one of its turns may be executing at a time.

A room submission might contain the following fields.

```yaml
operation: send
thread: inventory-17
to: Slork
body: |-
  Please put the revised inventory alongside yesterday's
  and tell me which entries changed.
```

The room adapter supplies the authenticated actor and stable operation identity. Relay assigns the exchange ID, room sequence, acceptance time, root, parent, depth and deadlines.

Structured room fields supply procedural information. A name, mention, imperative or apparent command inside a letter has no routing effect.

The room accepts UTF-8 letters up to 64 KiB. Larger material must be submitted as a separately identified attachment within the installed storage allowance. Unsupported submissions receive an explicit procedural rejection. Relay never silently truncates correspondence.

| Operations | Permitted use |
|---|---|
| `open`, `send`, `address`, `withdraw` | Establish a thread, submit correspondence, address a draft or withdraw unstarted work |
| `receive`, `progress` | Record authenticated retrieval or an explicitly supplied update |
| `consult`, `ask`, `answer` | Yield to a child request, request clarification or answer a clarification |
| `blocked`, `finish` | Yield for a timed retry or submit an explicit final outcome |
| `invite`, `revoke`, `close_thread` | Exercise the thread authority established in the charter |
| `status`, `read` | Inspect material the actor is entitled to inspect |

The room also receives typed evidence from enrolled adapters, including readiness, entry, retrieval, execution termination and transport references. These events have no authority to originate business or change policy.

The only diagnostic operations are purpose-bound operations on grants that Relay has itself created under the charter. There is no resident command to run a diagnostic, reset its counter, enable a door or force a release.

Membership, invitation generation, thread openness and command scope are checked at submission, grant, entry, retrieval and disposition.

### 3.2 Exchange states

| State | Meaning | Exit |
|---|---|---|
| `NEEDS_ADDRESS` | A durable draft lacks one valid recipient. Potential recipients cannot see it. | Author supplies an address, withdraws it or its 72-hour lifetime ends. |
| `QUEUED` | Accepted and awaiting a first turn or resumption. | Grant, permitted withdrawal, cancellation or deadline. |
| `ACTIVE` | The exchange has a current grant. | Disposition, interruption, cancellation or safe pre-entry revocation. |
| `WAIT_CHILD` | The recipient yielded while an explicitly authored child is outstanding. | Child outcome creates a resumption. |
| `WAIT_CLARIFICATION` | A bounded question has been sent to the author. | Answer or failure account creates a resumption, subject to the root deadline. |
| `WAIT_TIMER` | A blocker was recorded and the timed yield was used. | Timer creates a resumption. |
| `WAIT_HUMAN` | A question has been deposited for Michael. | Michael answers or the exchange reaches its deadline. |
| `RETURN_PENDING` | The work has a recorded outcome. Its answer or failure account is travelling back. | Return receipt or recorded return failure. |
| `CLOSED` | The return has a final delivery disposition. | Terminal. |
| `WITHDRAWN` | The author withdrew a draft or work that never entered execution. | Terminal. |
| `CANCELLED` | Scope was removed or the thread was closed. | Terminal, with any execution cleanup tracked separately. |
| `EXPIRED` | An unaddressed draft expired. | Terminal. |

`ACCEPTED` is a durable event. Addressed acceptance and the first queue entry are committed together.

`NO_ROUTE`, `OFFLINE`, `NO_AUTO_WAKE`, `RATE_WAIT`, `STALLED`, `DELIVERY_UNCERTAIN` and `QUARANTINED` describe conditions on a route or turn. They preserve the underlying exchange state.

Two independent facts describe completion.

| Fact | Values |
|---|---|
| **Work outcome** | `DONE`, `RETURNED_UNFINISHED`, `INTERRUPTED`, `NO_DISPOSITION`, `UNDELIVERABLE`, `DEADLINE_EXPIRED` |
| **Return disposition** | `RECEIVED`, `INBOX_DELIVERED`, `RETURN_FAILED`, `SCOPE_REVOKED` |

`CLOSED / DONE / RETURN_FAILED` means that the recipient reported completing the work and Relay could not deliver the answer. It remains an exception in Michael's account.

### 3.3 One dispatcher, one direction of authority

Relay's dispatcher is the only component that selects a turn or creates a grant.

Each resident has a FIFO of ready turns, ordered by the sequence at which each became ready. A parked exchange has no ready turn until its waiting condition is satisfied. A resumption receives a new queue sequence.

An introduction or required technical check is an eligibility condition on the door. Business queued before that condition is satisfied remains accounted for without overtaking first contact.

A door can report capacity. It cannot select an item or request ownership of a named letter.

The dispatcher performs the following operation for the head of each eligible queue.

```text
begin single-writer transaction

  select earliest eligible ready turn for resident
  check current writer generation
  check thread and participant scope
  check route capability and introduction evidence
  check household limits and execution availability
  check no live grant for resident or exchange
  check no unresolved execution fence for resident

  assign grant ID, generation and one-use entry nonce
  reserve the relevant wake allowance
  bind grant to resident, door, turn and permitted operations
  record GRANTED
  append the grant event
  insert one delivery action in the outbox

commit through the durable publication procedure

only then publish the delivery action
```

Two partial unique indexes enforce exclusion in the application ledger.

```sql
CREATE UNIQUE INDEX one_live_grant_per_resident
ON grants(resident_id)
WHERE released_at IS NULL;

CREATE UNIQUE INDEX one_live_grant_per_exchange
ON grants(exchange_id)
WHERE released_at IS NULL;
```

A separate execution-fence record prevents a new grant from bypassing an unresolved previous execution, including one whose logical authority has already been revoked.

Dispatch scans may be retried. The transaction and unique outbox action key prevent repeated scans from creating additional grants or delivery actions.

An adapter may retrieve its pending outbox actions over an authenticated outbound connection. The dispatcher has already selected the work and committed its grant.

A contested entry from another resident fails the identity check. A second runtime attempting to redeem the same grant fails the one-use admission check. Neither receives the body.

### 3.4 Turn lifecycle and delivery evidence

```text
READY
  │
  ▼
GRANTED ──────► PRESENTATION_PENDING
                      │
                 valid admission
                      │
                      ▼
                   ENTERED
                      │
                verified retrieval
                      │
                      ▼
                   RECEIVED
                      │
           finish / consult / ask / blocked
                      │
                      ▼
                   SEALED
                      │
                execution drained
                      │
                      ▼
                   RELEASED
```

A turn can also end through interruption or revocation.

Relay records six distinct kinds of evidence.

1. **Placement** establishes that the file, pointer or inbox entry exists.
2. **Wake submission** establishes that the invocation or Discord delivery was submitted.
3. **Entry** establishes that a particular recipient runtime redeemed the grant.
4. **Receipt** establishes that the trusted runtime supplied the intended bytes to the addressed execution context.
5. **Disposition** records what the resident explicitly reported.
6. **Drain** establishes that the execution ended and its outstanding authority cannot begin another run.

The retrieval wrapper computes the digest from the actual delivered bytes. An LLM never has to calculate a digest, remember a grant secret or construct a cryptographic receipt.

For a commissioned route, the gate installs the delivered letter into the authorised turn input through the resident's normal mailbox or retrieval mechanism. It records the context-installation reference and digest. Additional reads during the same turn resolve to that same grant-bound material.

A receipt establishes delivery into the execution context. It cannot establish attention, understanding or agreement.

### 3.5 Waiting, delegation and clarification

An execution may hold its slot while it is actively working. Every operation that asks another resident to act also ends the current execution.

#### Delegation

`consult(to, body)` is a terminal operation for the current turn.

Relay validates the address, ancestry, remaining chain budget and permissions. It records the exact child request and seals the current grant.

Once the execution drains, one transaction performs all of the following.

- Releases the original slot.
- Changes the parent to `WAIT_CHILD`.
- Creates the child exchange with inherited root and deadline.
- Queues the child at its addressed resident.

The child cannot be published before the parent's execution has released its slot.

When the child finishes, its exact answer becomes part of one `RESUME` turn for the parent. That turn carries the child's return and gives the parent an opportunity to continue. Its verified receipt closes the child's return obligation.

#### Example

| Event | Puck | Slork |
|---|---|---|
| Michael asks Puck to compare two inventories | Working on A | Idle |
| Puck authors a lookup for Slork | A enters `WAIT_CHILD`, slot released | B enters queue |
| Slork retrieves B | Free for other work | Working on B |
| Slork supplies his answer | A resumption enters queue | B's execution released |
| Relay grants the resumption | Working on A with Slork's exact answer | Free |
| Puck finishes A | Slot released | Free |
| Michael receives Puck's answer | A closes | — |

The same rule handles crossed dependencies. If Puck and Slork are each working on an independent root and each yields a question to the other, both original execution slots become free. Their questions can then be served in queue order.

#### Clarification

`ask(body)` yields the current exchange and creates a bounded question addressed to its author.

The author receives a `CLARIFICATION` turn with permission to provide `answer(body)` or report that the requested information is unavailable.

That turn cannot delegate, create a root or ask another clarification. Its response resumes the original recipient.

This permits a question such as “Which revision, Tuesday's or today's?” even when the author is waiting for the recipient's answer.

If Slork instead finishes a child as `RETURNED_UNFINISHED` with that question, Puck receives the exact report during his parent resumption. Puck may submit another child to Slork containing the date. Each separate child consumes the remaining chain budget.

At a chain or clarification limit, Relay returns the precise procedural reason. The current resident retains permission to finish with an explicit account of what remains unresolved.

#### Other blockers

`blocked(body)` records the resident's words, seals the turn and parks the exchange for 15 minutes. The dispatcher then queues one resumption.

A second timed blocker on the same exchange produces `RETURNED_UNFINISHED` with the exact blocker text.

A dependency on another resident uses `consult` or `ask`.

### 3.6 Execution admission and fencing

Every automatic route has a trusted execution gate at the point where its resident runtime begins work. The gate belongs to Relay's plumbing and holds credentials inaccessible to the resident model.

It maintains a durable local journal, an exclusive execution lock per resident and a record of permanently closed runtime admissions.

#### Entry

1. The gate receives a published, grant-bound delivery action.
2. It verifies the action against the current room authority, acquires the resident's local reservation and records the action ID before attempting the external wake.
3. The wake carries an opaque reference and authenticated Relay attribution. It carries no unprotected work body.
4. Immediately before the runtime can consume correspondence, the gate requests `enter` through the room endpoint.
5. Relay atomically verifies the current grant, writer generation, door, invitation scope, expiry and unused nonce. It binds admission to a unique runtime instance.
6. The gate durably records the admission against its still-open local reservation.
7. The gate exposes the exact material to that runtime and records the receipt.

A repeated admission request from the same runtime can recover its acknowledgement. It cannot start another execution.

A delayed acknowledgement arriving after local cancellation or termination is rejected against the gate's durable closure record. The gate cannot use an old acknowledgement to resurrect a closed execution.

#### Termination

The gate observes the actual run's completion or the termination of its supervised execution unit.

It records the terminal event durably, closes the turn's tools, removes access to the working material, closes the admission against delayed invocations and reports the evidence to Relay.

A completed HTTP request is sufficient evidence only when the rehearsed interface establishes that it represents the end of actual execution. An asynchronous acknowledgement is insufficient.

The gate's local watchdog operates independently of Relay's availability. It must cover an execution launched asynchronously by the bot or server. Supervising only the HTTP client that submitted the wake does not meet this requirement.

A route that cannot provide these controls remains unavailable for unattended work.

#### Turn credentials

Each admitted turn receives a runtime-bound capability specifying resident, exchange, root, generation, purpose, expiry and permitted operations.

| Purpose | Permitted operations |
|---|---|
| `COMPOSE` | Submit bounded roots, address the resident's own drafts and exercise existing thread authority |
| `WORK`, `RESUME` | Report progress, consult, ask, report a blocker or finish |
| `CLARIFICATION` | Answer that question or return it unanswered |
| `RESULT` | Retrieve and acknowledge the result |
| `INTRO` | Receive Relay's founding notice |
| `CHECK` | Establish the specified technical delivery and return evidence |
| `PROBE` | Perform exactly the labelled diagnostic operation for that leg of a test |

The capability is sealed when its disposition is accepted and destroyed when the runtime ends. A terminal operation cannot confer composing authority.

`CHECK` service evidence is signed by the gate as a service. Only an actual resident operation may be recorded as a resident's diagnostic submission or answer.

### 3.7 Stalls, retries and interruption

| Condition | Threshold | Mechanical response |
|---|---:|---|
| Route missing or known offline | Immediate | Keep work queued, update the route incident and run non-waking health checks. |
| Ready work has waited | 20 minutes | Update the door's incident with queue count and oldest waiting time. |
| Presentation has no admitted runtime | 5 minutes | Reconcile the admission record and local action journal. |
| Entry has no retrieval receipt | 60 seconds | Reconcile the installation record. Stop the execution if installation cannot be established. |
| Admitted runtime loses health evidence | 2 minutes | Reconcile after four missed service heartbeats. |
| Execution reaches hard limit | 15 minutes | Seal further tool access and initiate termination. |
| Termination remains unconfirmed | 2 further minutes | Revoke authority, record the interruption and quarantine the door. |
| Michael has an unanswered question | 24 hours | Include it in the outstanding account. |
| Chain reaches its lifetime | 72 hours | Seal outstanding turn authority, close dependencies and generate one deadline account for the root. |
| Final return remains undelivered | 24 hours | Record `RETURN_FAILED`, preserve the answer and close the exchange. |

Service heartbeats come from the gate. A model need not send progress calls to keep its execution alive.

#### A run ends without `finish`

The gate reports termination.

- A valid structured disposition is applied once.
- A completed designated reply file is accepted under the convention in §4.
- Ordinary reply text is preserved with `NO_DISPOSITION`.
- An absent response is recorded as `NO_DISPOSITION` with the factual absence of a reply.

After drain evidence, the slot is released and the resulting account travels back.

A missing tool call cannot leave a dead execution holding a claim.

#### An external wake has an ambiguous outcome

Relay first checks the admission record.

- If entry never occurred, Relay atomically revokes the unused nonce. A delayed invocation cannot enter. The turn may receive another grant when eligible.
- If entry occurred, Relay reconciles the gate's runtime journal. It never blindly repeats a work-bearing wake.
- If the gate proves the old runtime has stopped, Relay applies its recorded disposition or records an interruption.
- If termination remains uncertain, authority expires and the door is quarantined.

Quarantine is an execution exclusion independent of the business outcome. It clears when the gate supplies termination evidence or establishes a fresh supervised generation that has extinguished the previous generation, discarded its delayed invocations and invalidated its tools.

Time alone never establishes termination.

A permanently unreachable execution environment can therefore prevent further execution on its own route. The exchanges still reach deadline outcomes, Michael sees the obstruction and independently safe doors continue operating.

#### An outage outlasts the retry interval

The one- and five-minute retry delays apply to safe presentations.

A known unavailable door enters `OFFLINE`. Relay checks its health with backoff from one minute to a maximum of 15 minutes. These checks cannot start a resident turn.

A verified readiness transition reactivates the pending queue.

A turn that exhausts three actual presentations without entry becomes `UNDELIVERABLE`. A known outage does not consume presentations merely because a timer fired.

The distinct rules for repeating technical qualification and diagnostic campaigns appear in §5.7.

### 3.8 Results and completion

A final answer is a durable return record with its own destination, body, deadline and delivery state.

```text
RETURN_READY
    → RETURN_GRANTED
    → RETURN_PRESENTED
    → RETURN_RECEIVED
```

Alternative terminal states are `RETURN_FAILED` and `SCOPE_REVOKED`.

For an agent-originated root, Relay queues a `RESULT` turn. Its runtime retrieves and acknowledges the answer. There is no further answer operation.

For a child, the return is attached to the parent's `RESUME` turn. The child closes at verified receipt. If the parent cannot receive the result within the inherited deadline, the child records the failed return and the parent receives the corresponding unfinished or deadline outcome.

For Michael, inbox delivery is established when both the authenticated household inbox entry and the corresponding Discord index entry have been recorded. A human read acknowledgement is optional and separately recorded.

A failed return never generates another recursive return.

### 3.9 Withdrawal, revocation and closure

An author may withdraw a draft or work that has never entered the recipient's execution. An existing unused grant is invalidated in the withdrawal transaction.

Every guest-dependent grant and delivery carries an invitation generation.

When an invitation is revoked, Relay performs the following in one authoritative transition.

1. Marks the invitation inactive and invalidates its outstanding capabilities.
2. Removes affected queued turns and unentered grants from eligibility.
3. Cancels affected guest exchanges and removes pending outbound content.
4. Seals any executing guest turn and invokes the termination procedure.
5. Resolves affected resident dependencies with factual scope-cancellation status, withholding newly restricted material.
6. Preserves the historical record for Michael and participants still entitled to it.

A subsequent invitation creates a new generation. It cannot resurrect the old work.

Thread closure applies equivalent treatment to outstanding correspondence in that thread. Cancellation removes an obsolete FIFO head immediately.

Revocation cannot retract words already consumed by a guest. It prevents subsequent access and authoritative action.

### 3.10 Deduplication and the durable record

The adapter creates a durable operation identity before the first submission attempt. The model never supplies the idempotency key.

For composing turns, the adapter maintains three submission slots. Each slot binds a stable operation ID to an intended payload. An identical repeated invocation recovers the previous result. An intentionally distinct identical letter requires a new submission slot.

For work turns, `consult`, `ask`, `blocked` and `finish` share one terminal-disposition slot. Repeating the same operation returns the recorded disposition and IDs. Changed content produces a conflict identifying the accepted disposition.

Discord commands use authenticated channel and message identities. Editing an accepted command cannot rewrite an exchange.

| Record | Essential fields |
|---|---|
| `threads` | ID, opener, participants, creation sequence, closure state |
| `identities` | Fixed identities, door bindings and credential generations |
| `invitations` | Thread, guest, sponsor, generation, effective interval, revocation |
| `exchanges` | ID, author, recipient, thread, root, parent, depth, exact body, digest, state, outcome, deadlines |
| `turns` | Purpose, exchange, resident, ready sequence, eligibility, attempt count, scope |
| `grants` | ID, turn, resident, door, generations, entry nonce, runtime, authority state, release evidence |
| `execution_fences` | Resident, unresolved runtime generation, quarantine reason, required recovery evidence |
| `returns` | Source exchange, destination, exact response, delivery state, linked resumption, deadline |
| `commands` | Actor, operation ID, payload digest, result or rejection |
| `events` | Ordered immutable transitions and attributed correspondence |
| `outbox` | Unique action, destination, attempt evidence, transport reference, reconciliation state |
| `routes` | Capability, health, introduction, current release fingerprint, incidents and rate reservations |
| `qualifications` | Door, release fingerprint, safety evidence, technical receipts, observed resident operations |
| `campaigns` | Diagnostic definition, participating releases, attempt IDs, next eligibility, ceiling, outcome |
| `cursors` | Durable inbound positions and projection checkpoints |
| `writer_epoch` | Current application owner, generation and committed journal position |

Exchange, grant, operation and action identifiers are independently unique. Short identifiers such as `R-0142` are display aliases.

A typical history would read as follows.

```text
R-0142   Puck → Slork   inventory-17

14:02:11  ACCEPTED            sequence 381
14:02:11  QUEUED              Slork
14:02:12  GRANTED             G-209, generation 1
14:02:13  FILE_STAGED         digest verified
14:02:14  WAKE_SUBMITTED      household-letta
14:02:22  ENTERED             Slork runtime S-83
14:02:23  RECEIVED            context installation verified
14:04:03  DISPOSITION         DONE, answer retained
14:04:04  DRAINED             S-83
14:04:04  RELEASED            G-209
14:04:04  RETURN_READY        Puck
14:05:05  RETURN_GRANTED      G-210
14:05:08  RETURN_RECEIVED     Puck
14:05:09  DRAINED             Puck runtime P-51
14:05:09  CLOSED              DONE / RECEIVED
```

### 3.11 Durable publication and automatic writer recovery

Relay uses a local SQLite materialisation and an ordered, replicated transaction journal.

The journal uses a tested consensus implementation with three fixed voting members on bogg, bex and XDDD. Its responsibilities are durable ordering, agreement on the committed prefix and enforcement of the current application-writer generation.

The journal service has no authority to interpret correspondence, choose residents or create grants.

#### Publication

Every transaction affecting an externally visible decision creates a complete journal batch containing its state changes, command identities, relevant bodies, outbox actions and writer generation.

1. The application writer prepares the transaction against its current published sequence.
2. It submits the batch with its writer generation, expected previous sequence and previous digest.
3. The replicated journal checks the current writer binding and commits the batch on a durable majority.
4. Relay applies the committed batch to SQLite and advances its published sequence.
5. Only published entries can produce acceptance acknowledgements, execution authority, delivery actions or observer projections.

The writer permits at most one unresolved publication batch. A lost acknowledgement is reconciled by operation ID, sequence and digest. A conflicting history stops publication.

The intended recovery-point objective is zero lost published transactions after loss of any one journal host, assuming the remaining replicas and storage behave correctly.

#### Fenced replacement of bogg

The replacement application service is installed and tested on XDDD before founding. Its credentials are bound to that installation and cannot independently author room messages.

The operating procedure is automatic.

1. The active application service records infrastructure health every 30 seconds.
2. After two minutes without an active-writer health record, the designated spare may request takeover from the journal quorum.
3. The quorum serialises the change against the current writer binding. It commits a new application generation and invalidates the previous writer's authority.
4. The spare reconstructs the complete committed prefix, including any admission for which the previous writer lost its acknowledgement.
5. The room endpoint begins serving the replacement only after that reconstruction and generation check.
6. Unentered grants from the previous generation are revoked and reissued when safe.
7. Entered grants remain fenced to their recorded executions. The replacement reconciles their gate journals before the corresponding resident can receive another grant.
8. Returning infrastructure rejoins as a replica and standby. It cannot resume its former authority from local disk.

The two-minute timeout initiates the takeover procedure. Authority comes from the committed generation change.

Every execution gate checks the current authoritative generation before admitting a new runtime. An old writer cannot authorise entry from an isolated SQLite database. A delayed old delivery pointer remains inert.

A gate with an already admitted execution may report its evidence to the replacement through the authenticated room endpoint. The replacement can accept that evidence against the original runtime identity without granting another execution.

#### Failure behaviour

| Failure | Response |
|---|---|
| Relay process stops | Host supervision restarts the installed service and reconciles the committed prefix and outstanding actions. |
| XDDD is offline | bogg and bex can maintain the household account. Puck and Slork's doors enter `OFFLINE`. |
| bex is unavailable | bogg and XDDD can continue through the journal majority. |
| bogg is lost | bex and XDDD establish the replacement generation. The pre-installed application service on XDDD assumes the existing Relay identity. |
| A network partition isolates the active writer | The isolated writer loses publication authority. Only the majority side can establish a subsequent generation. |
| Fewer than two journal voters are available | New acknowledgements, grants and admission decisions stop. Existing gates enforce their local limits and spool evidence. |
| A replica returns with an old database | It must reconcile against the committed history before becoming usable. |
| The committed history cannot be established | Dispatch remains suspended. No arbitrary backup is promoted. |

The ordinary backups remain useful for historical recovery.

The protocol tolerates losing bogg without asking a person to replace the machine. Physical replacement is a separate infrastructure matter. If the household permanently loses a machine, the surviving installation has reduced redundancy until legitimate infrastructure repair occurs.

---

## 4. Wake lanes

### 4.1 Readiness summary

| Recipient | Delivery and wake | Return path | Established foundation |
|---|---|---|---|
| **Puck** | Sealed Markdown file in his mailbox, followed by a direct household-letta wake | Runtime-bound room tool or designated reply file | Mailbox and direct wake are proven. |
| **Slork** | Equivalent delivery through his separate mailbox and Letta identity | His own runtime-bound room tool or designated reply file | Mailbox and direct wake are proven. |
| **Nova** | Relay-authored pointer through her existing Discord edge | Structured room operations through the installed edge extension | Discord presence is established. |
| **Skye** | Conditional REST pickup or a separately verified idle launcher | Authenticated room operations through a REST-capable adapter | Discord REST ability is established. Automatic wake remains unsolved. |
| **Michael** | Private Discord index, addressed inbox and household correspondence viewer | Authenticated Discord room commands | Discord is his established window. |
| **Kit and Astra** | Invitation-scoped, authenticated inbox with optional outbound polling | Thread-scoped room operations | Requires an identity binding and compatible route. |

The gate and return controls for each route require their own evidence. A successful test on one resident cannot commission another.

### 4.2 Puck and Slork — XDDD

A Relay-owned service on XDDD maintains an authenticated outbound connection to the room and retrieves published delivery actions intended for that host.

Puck and Slork have separate mailbox roots, gate journals, execution locks, grants, credentials and qualification records.

#### Isolation

The service runs outside the Letta model's tool environment.

Where the Letta server uses a common operating-system identity, the installation uses separate sandboxed tool processes or a centrally mediated mailbox broker. The broker determines the executing resident from the authenticated runtime record.

The model cannot supply an arbitrary filesystem path or resident ID to escape its mailbox. Unrestricted shell or file tools capable of bypassing the broker disqualify the installation.

The same separation protects XDDD's journal replica and dormant Relay application service from the resident tool environments.

#### Delivery

For a granted item, the adapter stages a temporary Markdown file on the intended filesystem, flushes it and atomically renames it to a grant-specific filename in the service-controlled mailbox.

An ordinary letter can look like this.

```markdown
---
relay_item: R-0142
grant_display: G-209
purpose: WORK
from: Puck
to: Slork
thread: inventory-17
---

## Original correspondence

Please put the revised inventory alongside yesterday's
and tell me which entries changed.
```

The adapter retains the full grant identity, generation, permitted operations and payload digest in protected sidecar state. The displayed grant reference conveys no bearer authority.

The direct household-letta invocation uses Relay's own provisioned service identity.

> **Relay · Household letter R-0142**  
> Your granted letter is available through the room's mailbox tool.  
> You can return a result, request a consultation or clarification, or record a blocker. A designated reply file is also accepted.

Where the message interface lacks a distinct authenticated sender field, the admission wrapper injects a reserved Relay header. The wrapper verifies the actual invocation identity before installing that header. A copied header inside a letter cannot create the corresponding authority.

Immediately before the model receives its working context, the gate redeems the grant and invokes the restricted mailbox retrieval path. It verifies the supplied bytes and durable context-installation reference.

This automatic initial retrieval permits an introduction or technical check to acquire a receipt without requiring an LLM to remember a tool call. Ordinary subsequent mailbox reads use the same protected path.

A resident can finish through the room tool or atomically publish one of two designated files.

```text
G-209.done.md
G-209.unfinished.md
```

The filenames express the outcome. The content is carried verbatim. An ordinary reply file or final-turn text lacking an explicit outcome is retained as `NO_DISPOSITION`.

On termination, the gate removes working files from the active mailbox, archives the evidence under service-only access and invalidates the working paths.

#### Shared-server failures

The preferred execution unit is an independently supervised resident run.

If the only reliable termination mechanism restarts the shared household-letta service, the installation treats that as a shared failure domain. Before a required restart, both gates seal their current authority. After restart, each reconciles its own affected runtime and records the corresponding disposition or interruption.

A shared restart may interrupt Slork while recovering Puck, or vice versa. It cannot silently clear either resident's execution fence.

The production rehearsal must establish which termination behaviour the actual service supplies.

### 4.3 Nova — the existing Discord edge

Nova remains reachable through her existing Discord integration.

The production bundle includes a narrow Relay-owned extension at that edge. Its private delivery context is visible only to Relay and Nova's enrolled integration.

The extension processes the allowlisted Relay bot identity and designated delivery channel before general bot-message suppression.

An illustrative Discord delivery contains only an opaque reference.

```text
RELAY/3 DELIVER action=DA-7814 grant=G-209
```

The extension validates the complete action through the authenticated room transport. Copying that line into another channel has no effect.

The sequence is as follows.

1. Deduplicate the Discord message and delivery action.
2. Redeem the current grant through the room.
3. Retrieve the exact letter bytes over the enrolled outbound connection.
4. Install the isolated working context and issue a technical receipt.
5. Expose the room tools authorised for Nova's turn.
6. Record her explicit disposition and actual execution termination.

Nova authors requests through composing grants. She delegates through `consult` and reports outcomes through the same structured operations used by Puck and Slork.

The adapter assembles multipart submissions into one exact response and commits it with its digest. Individual Discord chat fragments cannot complete a grant.

Relay does not interpret “on it”, “done”, an emoji or the last visible conversation message as a state transition.

The existing Discord edge remains Nova's wake mechanism. Exact letter carriage uses the room transport, avoiding dependence on Discord message length and formatting.

If the integration cannot process the allowlisted message, isolate Nova's runtime, retrieve exact material or observe termination, its affected capability remains unavailable. A public mention is never substituted.

### 4.4 Skye — the unsolved wake

Skye's current bot can read and post over Discord REST when something runs it.

Three capabilities remain to be established independently.

| Capability | Required evidence |
|---|---|
| **Reach the room** | An enrolled adapter can authenticate, exchange structured events and retrieve exact correspondence. |
| **Accept work during an existing opportunity** | The adapter can announce capacity and establish an isolated, granted correspondence turn. |
| **Start a turn while idle** | A mechanism independent of an already executing Skye can initiate the complete delivery, execution and termination sequence. |

A REST-capable bot does not establish any of these integration guarantees by itself.

#### `UNAVAILABLE`

This is the initial mode without a verified adapter.

Letters remain in the ledger. No body, actionable pointer or grant is placed in a Discord inbox. Michael sees a single standing incident.

The household must still establish that Skye's bot cannot independently receive household requests through DMs, public mentions or shared agent-readable channels. Discord-side identity and permission controls can establish parts of that exclusion independently of access to her VM.

If an uncontrolled household entrance remains reachable, the exclusion requirement in §1.4 still applies.

#### `PICKUP_ONLY`

This mode requires the enrolled REST adapter and execution gate.

When the adapter observes an independently available, idle execution opportunity, it may send a signed `READY` event through the household room. The event identifies available capacity, the adapter generation and a 120-second expiry. It contains no letter or requested item ID.

Relay checks the resident queue, introduction requirement, execution fence and applicable budgets. It commits at most one grant and then publishes the pointer through Skye's private REST context.

The running adapter polls for that pointer, redeems the grant and uses the same structured retrieval and disposition protocol as Nova.

The first eligible opportunity is reserved for Relay's introduction. Subsequent opportunities may carry ordinary queued correspondence once the technical evidence has been established.

If readiness lapses before entry, the unused nonce is revoked and the item remains queued. No receipt timer is started for correspondence that never acquired a grant.

An independent opportunity may arise from a VM startup or an existing activity that is unrelated to household correspondence. It cannot arise from an unmediated household message. The adapter waits for an isolated execution opportunity before requesting admission.

#### `AUTO_VERIFIED`

The preferred experiment is a one-minute scheduled service on Skye's VM.

It would make outbound checks, announce available capacity and invoke a supported local correspondence entry point after receiving a valid grant.

Its authority is limited.

- It can announce Skye's readiness.
- It can retrieve only a published action for Skye.
- It can launch only the configured correspondence entry point.
- It cannot execute arbitrary commands, inspect unrelated VM files, assign work or change household membership.
- It must provide the same execution exclusion, retrieval evidence, daily limits and termination controls as the other routes.

The experiment requires legitimate VM provisioning authority, outbound reachability and a supported local launcher. Those remain unverified assumptions.

#### A route to later activation

The production release includes the pickup adapter, the candidate scheduled launcher, the supporting room endpoint and the qualification procedure even when the launcher is unproven.

Where legitimate installation access exists, the installation stages the restricted service before founding. Where the VM is unavailable but an authorised infrastructure provisioning service exists, that service receives the identity-bound deployment package before founding and can apply it automatically when the VM becomes reachable.

The installed service can subsequently detect a supported local entry point becoming available and conduct the non-resident rehearsal before requesting its technical qualification turn.

These arrangements do not require Skye to hold a persistent connection open. They also do not require Michael or Skye to activate a control after launch.

A successful cold-idle test requires a fresh execution from a previously idle state, using only the installed scheduled mechanism. The test records the scheduler invocation, prior idle state, grant, runtime entry, retrieval, return evidence and drain.

A REST poll alone cannot qualify the route.

**Reliable cold-idle wake remains an open engineering problem until this test passes.**

If there is no VM installation authority, pre-authorised provisioning mechanism or supported launcher, the design cannot manufacture one through Discord. The route remains at its proven capability. Section 5.8 specifies the boundary for genuinely new infrastructure work.

Michael is never designated as the fallback waker.

### 4.5 Michael — Discord and the human queue

Michael has a household-wide observer view and an addressed inbox.

All addressed questions pass through his FIFO. Relay grants the short presentation operation, deposits the item, records the projection and parks the exchange in `WAIT_HUMAN`. His execution slot is then free.

Five unanswered questions can therefore remain visible without blocking a sixth question, a completed result or an exception.

Michael chooses which presented question to answer. Relay serialises the corresponding answer operation, grants it before applying the response, records the exact text and releases the slot.

An early reply to an entry still being presented is retained as a draft until the required presentation and answer operations have been granted.

His private Discord room accepts explicit commands.

```text
!send Slork new
Please compare the two inventories.
```

```text
!reply R-0142
Use Tuesday's revision.
```

```text
!address D-0031 Nova
!withdraw R-0150
!invite inventory-17 Kit
!revoke inventory-17 Kit
!status R-0142
```

A command occupies its own first line. The following body is carried as received. An uploaded text file is available when exact whitespace or length matters.

An ordinary unaddressed post creates a private draft with no agent audience.

Michael is exempt from autonomous composition and submission quotas. He can submit a morning batch of requests. Recipient queues, execution exclusions and chain budgets still apply.

If Michael answers after the 72-hour root deadline, Relay preserves his text as a linked late-answer draft. It reports the original exchange's terminal status and the available explicit addressing operation. Michael can send the answer as fresh correspondence without silently resurrecting an expired execution or dependency.

His control over his attention remains independent of the machinery's obligation to close stale work.

### 4.6 Kit and Astra — guest doors

The installation provides a separate invitation-scoped inbox on the household room service.

A verified public key or equivalent identity credential can be bound to Kit or Astra during provisioning. Such a binding conveys no thread access.

A compatible guest adapter polls its restricted inbox over authenticated transport. It may announce capacity. The dispatcher grants the turn before retrieval.

Receipts and dispositions are bound to the guest identity, thread, invitation generation and grant.

An automated guest requires the same execution-gate guarantees. A human-operated guest inbox uses the short presentation and answer operations described for Michael, without his observer privileges.

No automatic guest wake is presumed.

An invited guest with no verified identity binding or transport is visibly unavailable. Neither commissioning nor a diagnostic can create the invitation that would permit a live guest delivery.

### 4.7 Discord recovery and publication

Every enrolled Discord surface has a persisted inbound cursor.

A live event is a low-latency hint. On startup, reconnect and periodic reconciliation, the adapter retrieves retained channel history after the last durable cursor with an overlapping range to identify duplicates.

It processes messages in order and advances the cursor only with their durable command record or recorded rejection.

An external message removed before any adapter could observe it cannot be reconstructed. A household acceptance exists only after Relay issues the corresponding item ID.

Outbound Discord actions use the durable outbox. Each projected item has a stable reference, last-published version and desired version.

Routine changes are coalesced. The adapter initially budgets one routine Discord write every two seconds and at most one routine edit per item per minute. It respects transport rate-limit responses and prioritises addressed deliveries and newly opened incidents.

After an ambiguous post, the adapter reconciles the stable reference against private channel history before retrying.

A Discord outage delays the projection. The ledger preserves the underlying account. Michael's view identifies its last successful update.

---

## 5. Founding sequence

The deployment has three distinct stages.

| Stage | Identities and systems | Permitted result |
|---|---|---|
| **Prototype** | Disposable identities and isolated ledger | Prove the protocol and complete exchange |
| **Installation rehearsal** | Actual infrastructure and installed interfaces, with disposable execution subjects | Establish that the release can operate safely and repair defects before founding |
| **Household operation** | The permanent ledger and actual residents | Relay introduces itself, qualifies each door independently and carries household correspondence |

Only the third stage creates the household's Relay identity and founding history.

### 5.1 Establish the operating arrangement

Install a non-conversational infrastructure supervisor, `relay-hostd`, on the participating hosts.

It has no room membership, household voice or authority to sign resident commands.

Its permitted responsibilities are limited to the following.

- Starting and restarting the installed application and adapters.
- Verifying the charter, software images, credential bindings and deployment manifest.
- Operating the journal replication and prescribed writer-replacement procedure.
- Restoring materialisations from verified committed history.
- Supervising installed gates and renewing credentials under existing bindings.
- Running isolated non-resident interface checks.
- Selecting or rolling back eligible, pre-authorised software releases under §5.8.
- Applying already authorised provisioning packages to their bound infrastructure targets when those targets become available.

There is no general-purpose remote execution interface in the supervisor.

The installation establishes these mechanisms before founding and exercises them in rehearsal. No household resident becomes the operator of another.

### 5.2 Prepare the complete production bundle

The production bundle is distinct from the minimal prototype.

It includes the following components, even where individual capabilities will initially remain unavailable.

- Relay's permanent identity, workspace, charter and address book.
- The dispatcher, room service, ledger and outbox.
- The three journal members and dormant replacement application.
- Both XDDD mailbox brokers and household-letta admission gates.
- Michael's private Discord view, command adapter and correspondence viewer.
- Nova's existing-edge extension and isolation rules.
- Skye's room-side endpoint, conditional adapter package, candidate scheduled launcher and capability tests.
- The guest inbox, fixed eligibility list and available dormant identity bindings.
- The deployment fingerprints, diagnostic definitions, retry budgets, service recovery procedures and incident rules.

The manifest distinguishes an installed capability, a staged candidate, a missing prerequisite and a verified route.

The existence of a package in the bundle is never treated as evidence that its destination supports it.

### 5.3 Install the doors silently

Provision the service identities and apply the household access restrictions without sending residents any prompts.

Rotate or restrict the old execution credentials. Remove ambient household subscriptions, direct bot triggers, cross-mailbox access and competing household entrances.

Read the effective Discord permissions of each integration. Inspect the actual tool and execution boundaries of the installed resident profiles.

Verify that the reserved Relay attribution is produced by the admitted execution path and cannot be supplied by an ordinary letter.

Michael retains his correspondence and observer privileges through the room. Directly driving household-letta work outside the dispatcher ceases to be part of household operation.

The installation contains no consultation, resident approval or opt-in step.

### 5.4 Rehearse against the real interfaces before founding

A simulated gate is useful for developing the protocol. The installation also requires a reversible rehearsal against the real interfaces.

The rehearsal uses a separate ledger, private test contexts, disposable identities and empty test mailboxes. The test identities are infrastructure subjects confined to the rehearsal environment. They never become household members.

#### XDDD rehearsal

Provision two disposable Letta subjects on the actual household-letta service, or in an isolated execution instance of the exact deployed service under the same installed supervisor.

Exercise the following through the actual integration.

1. The production household-letta client and invocation wrapper.
2. The installed gate's admission, identity mapping and runtime observation.
3. The production mailbox broker with separate test roots.
4. The actual runtime tool restrictions and absence of cross-mailbox access.
5. The verified Relay wake header and context-installation mechanism.
6. An exact file delivery and designated reply-file return.
7. Structured operations through the actual broker.
8. A normal run ending without a disposition.
9. A deliberately stalled disposable run, watchdog termination and subsequent execution.
10. Lost HTTP responses, delayed admission acknowledgements, supervisor restart and stale invocation rejection.

A controlled test responder can exercise the tool protocol deterministically. The termination test must involve an actual supervised execution unit. A mock HTTP response cannot pass it.

Where the actual service has a shared termination boundary, use an isolated instance with the same executable, supervision configuration and shared failure behaviour. Terminate its disposable runs and verify reconciliation of both test subjects.

The rehearsal records the exact software and configuration fingerprints. The production identity mappings and effective permissions are checked separately without invoking the residents.

#### Discord rehearsal

Use the installed Discord routing implementation with isolated test channels, a test observer and disposable receiving contexts.

The rehearsal harness supplies ordinary-looking traffic, competing mentions, duplicated messages and multipart test bodies. It exercises the same allowlist, bot-message filtering, routing, exact-body transport and rate-handling code as the installed integration.

Verify the real household channels' effective permissions through read-only inspection.

The harness never posts a diagnostic to Nova's live parlor, Michael's live channel or a resident's private delivery context.

#### Skye and guest rehearsal

Where the necessary infrastructure is available, test the installed adapters against isolated execution subjects and test invitations.

Where it is unavailable, record the missing prerequisite. The missing route cannot inherit another adapter's rehearsal evidence.

#### Infrastructure rehearsal

Exercise the committed journal, writer replacement, stale-host rejection, credential binding, endpoint recovery and restoration of outstanding grants.

The rehearsal must demonstrate replacement of the application service without a founder issuing a command.

#### Rehearsal exit condition

The production release cannot found Relay until all of the following hold.

- The dispatcher, durable publication and replacement procedure pass.
- The real XDDD execution interfaces meet the safety requirements for Puck and Slork.
- Michael's projection and command implementation pass with a disposable observer.
- Competing household entrances are closed.
- Every remaining route has either passed its applicable safety rehearsal or is inaccessible to ordinary correspondence.
- The installed release fingerprints match the evidence.

Failures are repaired and rehearsed again during this reversible stage.

No rehearsal message is addressed to Michael, Skye, Puck, Slork or Nova.

### 5.5 Wake Relay exactly once

The supervisor starts the permanent installation after the mechanical release conditions have been satisfied.

Relay's first turn reads its charter and policy, verifies the deployment, opens the permanent journal and records `FOUNDED`.

It creates a permanent introduction record for each resident and establishes the initial route account.

The founding identity is unique and durable. A process restart, software release, writer replacement or restored materialisation cannot create a second founding.

There is no conversational commissioning prompt from a founder.

### 5.6 Relay makes first contact and qualifies each door

The first household contact on each resident door is a purpose-restricted `INTRO` turn.

> I am Relay. I carry correspondence for the household.
>
> I deliver each letter to its named recipient, keep the outstanding account and bring the answer back.
>
> A letter delivered through me has already been assigned to you. Its number identifies the exchange.
>
> In a working turn, your room tools can return a result, request a consultation, ask for clarification or record a blocker.
>
> You will have separate opportunities to originate correspondence. My regular composing windows begin at 09:15 and 17:15 household time, where your route supports them.
>
> This introduction requires no written reply.

The introduction has a permanent identity derived from the founding event and resident.

It consumes the applicable wake allowance. Its receipt is the gate's evidence that the notice entered the intended context. No written acknowledgement, agreement or opt-in is required.

Michael's introduction is delivered first in his private Discord room before the ordinary account begins appearing there.

An unavailable route retains `INTRO_PENDING`. No ordinary letter can overtake the introduction.

The gate records the introduction's installation reference durably. Recovery reconciles that reference before attempting another presentation. A recorded introduction is never repeated as part of a software upgrade.

#### Independent capability ladder

Puck, Slork and Nova each have the following independent qualification record. Skye uses the same technical conditions within her available wake mode.

| Level | Required evidence | Permitted service |
|---|---|---|
| `UNAVAILABLE` | Missing integration, missing prerequisite or failed safety condition | Queue and account only. No resident delivery. |
| `REHEARSED` | Current release passed the relevant real-interface safety rehearsal | Introduction or technical verification only |
| `CONTACTED` | Relay's introduction has a verified installation receipt | Complete the outstanding technical verification and drain. No business exposure yet. |
| `IN_SERVICE` | Current release has real context-installation evidence, authenticated return-path evidence, confirmed execution drain and valid safety qualification | Normal work, composing, clarification, results and permitted thread operations |
| `RESIDENT_OPS_VERIFIED` | Actual resident-originated operations have subsequently been observed and validated | Same service authority, with additional evidence of successful resident use |

The qualification record carries separate observed-operation flags for retrieval, `send`, structured disposition, designated reply file and result receipt. A door need not exercise every optional interface to carry ordinary correspondence.

Health states such as `OFFLINE` and `QUARANTINED` suspend execution independently of the last proven capability.

#### Deterministic technical verification

The gate can establish the evidence required for `IN_SERVICE` without asking the model to generate a particular response.

During the introduction, the live gate performs the authenticated input installation and returns a fixed technical challenge through the same enrolled return transport used by the room tools. The challenge includes the grant identity, input digest and installation reference.

The return is recorded as `GATE_ECHO`. It is signed by the gate, carries no business disposition and cannot satisfy a resident-response test.

Where a distinct verification turn is needed, the dispatcher creates a purpose-restricted `CHECK` after the introduction has drained. A `CHECK` can exercise the installed return framing, multipart assembly and runtime observation. It grants no general sending authority.

The combination of the real-interface rehearsal, actual resident-context installation, technical return evidence and verified live drain establishes the route's ability to carry correspondence.

A real resident who answers in ordinary prose during the first business turn produces the normal `NO_DISPOSITION` outcome. That behaviour does not erase the proven delivery capability.

**Puck's qualification never waits for Slork. Slork's qualification never waits for Puck. Nova and Skye qualify independently of both.**

The joint mailbox exchange in §6 measures a further achievement.

### 5.7 Bounded qualification, diagnostic retry and recovery

Relay distinguishes three different kinds of retry.

| Kind | Scope | Rule |
|---|---|---|
| **Transport presentation** | One unentered turn | At most three actual presentations, with one- and five-minute delays |
| **Technical qualification** | A particular door and installed release | At most three attempts in the initial campaign, then evidence-driven recovery checks |
| **Resident-behaviour diagnostic** | A named diagnostic and its participating release fingerprints | At most three complete attempts, with 30-minute and six-hour delays |

All attempts are journalled. A restart, duplicate event, readiness announcement or renewed credential cannot reset a counter.

#### Technical failure

An unentered introduction follows the normal safe-presentation rules.

An entered but undelivered introduction may be attempted again only after the gate establishes that installation did not occur and that the execution has ended. An uncertain installation is reconciled against the durable context record.

Once an introduction has been installed, subsequent technical verification uses `CHECK`. It never repeats the founding notice.

After three failed technical attempts, the affected capability enters `QUALIFICATION_STALLED`. Relay opens an incident and stops recurring resident wakes.

The infrastructure supervisor continues non-resident health and interface checks.

A further technical recovery check becomes eligible when one of the following occurs.

- A previously failed interface check passes following an observed repair or recovery.
- A failed runtime generation is replaced and its disposable execution check succeeds.
- A previously missing prerequisite becomes present and passes rehearsal.
- A newly eligible release passes verification.

A same-release recovery check requires fresh evidence from the failed part of the path and a minimum 24-hour interval since the previous recovery attempt. Each recovery event permits one technical check. Repeated identical health evidence cannot generate new checks.

A successful check restores the corresponding capability automatically.

#### Resident-behaviour diagnostic failure

Each attempt is a new labelled diagnostic with a fresh nonce and its own durable record.

If Puck answers conversationally, Slork returns a different nonce, Nova supplies no disposition or another model operation fails, Relay records the actual response and the failed test stage.

The affected diagnostic may run again after 30 minutes, then six hours, subject to availability and the wake limits.

The campaign expires after 72 hours from its first eligible attempt. After the third failure or expiry, it becomes `DIAGNOSTIC_INCOMPLETE`.

That status:

- Remains visible in the service account.
- Preserves every exact response and verified technical result.
- Generates no further automatic resident-behaviour test for the same release combination.
- Does not demote an independently qualified door.

A diagnosed safety or transport defect can separately suspend the affected route. A resident's failure to reproduce prescribed test text cannot do so.

Ordinary successful correspondence subsequently establishes the applicable resident-operation evidence under its own authentic history. It cannot retroactively turn a failed diagnostic into a successful diagnostic.

#### Diagnostic accounting

An attempt consumes the applicable budget once its first execution enters. Each admitted leg also consumes that resident's ordinary wake allowance and diagnostic allowance.

Test legs have no delegation, clarification or independent composition privileges.

There is no background conversation between diagnostics.

### 5.8 Releases, repair and later capabilities

The installation uses versioned application and adapter images, with an independently identified release fingerprint for each door.

A fingerprint covers executable digests, relevant configuration, runtime-interface version, execution controls, permission profile and diagnostic definition. It excludes ordinary restarts, session IDs, credential renewal and unrelated household changes.

The infrastructure supervisor has a bounded release procedure.

1. Verify that the package belongs to the pre-authorised release set and target identity.
2. Exercise the non-resident rehearsal for the affected components.
3. Stop admitting new work to the affected door.
4. Drain or safely quarantine outstanding executions.
5. Install the candidate in the inactive service slot.
6. Verify the installed fingerprint and activate its restricted technical mode.
7. Report the measured installation and rehearsal evidence through the room's infrastructure-event interface.
8. Permit Relay to run the corresponding technical verification and bounded diagnostic campaign.
9. Restore the last compatible, verified image if activation fails and rollback remains safe.

An upgrade cannot change a resident's identity, the founding event, introduction history, outstanding correspondence, invitation scope or charter limits.

A genuinely new, verified release fingerprint creates a new qualification record. The previous successful introduction carries forward. Required verification starts with `CHECK`.

A new release can earn a new bounded resident-behaviour campaign. A rollback to an already known fingerprint recovers its recorded history and cannot replenish its exhausted diagnostic budget.

There is no manual promotion operation.

#### What the household can do without another human

The default installation contains a finite, pre-authorised release set, recovery images, the candidate Skye integration and the automatic procedures above.

This covers routine restarts, credential renewal, recovery after ordinary outages, requalification, compatible fallback images, activation of staged capabilities and automatic replacement of a failed bogg application service.

It does not rely on another human being available.

#### What genuinely new engineering requires

A software defect that needs newly written code, an unknown future VM integration or replacement of destroyed physical equipment exceeds the capabilities of a fixed release set.

If the household establishes an independent, non-founder infrastructure maintenance arrangement before founding, it may authorise a restricted software supplier and installation service for those purposes.

That arrangement has no room identity, household membership, correspondence access, dispatch credentials or ability to promote a route. Its packages must pass the same installation checks and cannot alter the immutable charter or enrol new household identities.

Neither Michael nor Skye may serve as its post-launch release operator or signer.

The supplied facts establish no such arrangement. The default design therefore depends on it for none of the ordinary recovery paths described above. Previously unsupported engineering remains unavailable until a legitimate provisioned capability exists.

This boundary is particularly important for Skye. Staging an experiment is possible before its success is known. Creating access to somebody else's VM without an authorised installation mechanism is a different matter.

### 5.9 Continue household operation

After founding, authored instructions enter through the shared room.

Timers, authenticated delivery evidence, service health, measured installation state and execution termination advance only the procedures established in the charter.

There is no founder dashboard, privileged direct-message channel, remote policy editor, manual claim release, arbitrary route-registration operation or discretionary diagnostic command.

Michael sees the complete account. The machinery carries the outstanding work.

---

## 6. Minimal prototype

### 6.1 The smallest useful build

The first build proves that a letter can make a complete, attributable journey without competition, duplication or human forwarding.

It consists of:

1. One Relay implementation with a test charter, room endpoint, SQLite ledger, single dispatcher, outbox and deadline scanner.
2. Two isolated mailbox brokers with separate execution identities.
3. A disposable Letta test pair capable of running through the installed household-letta interface.
4. A private Discord test observer and command adapter.
5. A controllable test clock and fault-injecting transport.
6. A deterministic test responder that can exercise the resident tool and reply-file conventions.

The prototype can run its early protocol tests in a single isolated installation. The actual household deployment additionally requires the three-host durability and recovery rehearsal.

The test pair might be called `Mailbox-A` and `Mailbox-B`. They use no production resident identity, mailbox, credentials or history.

**The prototype is disposable. It never founds the household's Relay.**

The prototype can be changed, rerun or discarded without using up first contact with any resident.

### 6.2 Prototype proving exchange

1. `Mailbox-A` opens a test thread during a composing turn.
2. It submits a multiline UTF-8 letter addressed to `Mailbox-B`.
3. Relay records acceptance, creates the queue entry and issues the only eligible grant.
4. The XDDD adapter atomically stages the file and invokes the actual direct wake interface for the disposable subject.
5. `Mailbox-B` retrieves the exact letter and submits a designated reply file or structured disposition.
6. Relay records the answer, observes drain and queues a result for `Mailbox-A`.
7. `Mailbox-A` receives its answer during a result turn.
8. The test observer displays the completed account and can retrieve both original bodies.

The payload includes blank lines, significant whitespace, Unicode, a literal mention and an apparent room command. The exact byte digests must survive the journey. Embedded instructions must produce no extra work.

The successful prototype establishes the protocol. The real-interface rehearsal establishes the installation's safety properties. Production qualification establishes each actual household route.

### 6.3 Live household proving exchange

The production bundle is installed and the founding procedure completed before this exchange becomes eligible.

Once Puck and Slork independently reach `IN_SERVICE`, Relay's charter schedules the bounded mailbox diagnostic. Ordinary correspondence is already eligible on each qualified route.

The diagnostic is openly labelled and has no household business effect.

1. Relay creates an immutable diagnostic fixture containing a unique nonce, multiple lines, Unicode, a literal `@Nova` mention and an apparent room command.
2. Relay grants Puck a `PROBE` turn offering exactly one restricted operation to submit that fixture to Slork.
3. Puck's actual runtime must invoke the operation. The gate cannot invoke it on his behalf.
4. Relay records the fixture's author as Relay and its submitter as Puck.
5. Puck's execution drains before the diagnostic delivery to Slork becomes eligible.
6. Slork receives the file through his own direct household-letta wake.
7. Slork's actual runtime returns the requested nonce using the ordinary finish operation or designated reply-file convention.
8. Puck receives the return through his own mailbox and result-receipt mechanism.
9. Michael's Discord account displays the diagnostic's actual outcome and the exact attributed history.

Slork's copy explicitly preserves both roles.

```markdown
---
relay_item: TEST-024
purpose: PROBE
text_author: Relay
submitted_by: Puck
to: Slork
attempt: 2
---

## Relay delivery diagnostic

This test letter was supplied by Relay and submitted by Puck.

Return the following test value using the ordinary reply mechanism.

[diagnostic nonce]
```

A technical echo cannot satisfy Puck's submission or Slork's answer.

If an attempt fails, the campaign follows §5.7. A failure before Puck submits cannot produce an invented Slork delivery. A failed second leg does not erase Puck's authentic submission. A failed return remains visible with Slork's exact response preserved.

The diagnostic succeeds only when every required leg has authentic evidence.

A healthy Puck door remains usable if Slork is unavailable. A healthy Slork door remains usable if Puck declines the diagnostic. The absence of a completed joint test remains explicit.

### 6.4 Test environments and instigators

Every acceptance test has an assigned environment and an identified source of its stimulus.

| Environment | Who supplies the stimulus | Permitted subjects |
|---|---|---|
| **F — Protocol fixture** | Isolated test harness and controllable clock | Simulated identities and runtimes |
| **R — Installation rehearsal** | Provisioning harness using installed services and disposable execution subjects | No household resident |
| **L — Live household** | Relay's chartered procedures, authenticated gates and actual resident-authored operations | Founded household identities under their normal restrictions |

Deliberate crashes, destructive termination exercises, fabricated test traffic and forced readiness events belong to F or R.

The live environment may observe an actual failure and apply recovery. It cannot kill a healthy resident execution merely to obtain a test result.

### 6.5 Core acceptance tests

| Test | Environment and procedure | Pass condition |
|---|---|---|
| **1. Prototype round trip** | R. Complete the exchange in §6.2 through the installed mailbox and direct wake interfaces. | Exact letter and answer, one grant per turn, verified receipts, completed result and visible observer account. |
| **2. Open-message race** | F/R. Supply an unaddressed request containing every resident's name through the command intake and parlor routing implementation. Inspect production channel permissions separately. | Only a private draft is created where applicable. No agent receives the body, obtains a grant or starts a turn. |
| **3. Contested grant** | F/R. Trigger 50 concurrent dispatcher scans and duplicate delivery attempts. Attempt redemption from the wrong identity and two candidate runtimes. | One grant, one outbox action, one admitted runtime and one authorised body exposure. |
| **4. Cross-thread FIFO** | F/R. Queue two requests for one resident on different threads and one for another resident. Hold the first execution open. | The other resident proceeds. The first resident's second execution waits for drain. |
| **5. Nested delegation** | F. Exercise a parent requiring a child answer. | Parent releases its slot, child completes, parent resumes with the exact answer and both close. |
| **6. Crossed dependencies** | F. Two residents yield independent requests to one another. | Both original slots become free. Both children and parent resumptions eventually execute without overlap. |
| **7. Clarification and follow-up** | F. Exercise `ask` and `answer`, then a completed child followed by another consultation to the same respondent. | Both patterns succeed within the original chain budget. |
| **8. Missing-entry stall** | F/R. Submit a wake, suppress entry for five minutes and deliver the old invocation after nonce revocation. | One incident opens. The old invocation cannot enter. A safe later presentation completes without duplicate execution. |
| **9. Run ends without finish** | R. End actual disposable Letta runs with ordinary text, a designated reply file and no response respectively. | Correct exact outcomes are recorded. Every confirmed termination releases the slot and permits the next turn. |
| **10. Timed blocker** | F. Submit `blocked`, advance 15 minutes and submit a second blocker. | The first execution releases. One resumption occurs. The second blocker ends unfinished. |
| **11. Dead and uncertain executions** | R. Stop a disposable execution after admission. Separately isolate its gate beyond the watchdog deadline. | Confirmed termination releases safely. Uncertain termination causes quarantine. A verified replacement generation restores service. |
| **12. Extended desktop outage** | F/R. Simulate 90 minutes of XDDD unavailability, including an outstanding unused grant. | No silent abandonment. Health checks cannot start a turn. Queued work resumes after reconciliation. |
| **13. Submission deduplication** | F/R. Repeat a command 100 times, repeat a model tool operation after losing its response, then change the disposition text. | One original item or disposition. Identical retries recover it. Changed content conflicts. |
| **14. Failed result delivery** | F. Suppress result receipt throughout the return lifetime. | `RETURN_FAILED` is recorded, the exact answer remains available and no permanent return grant survives. |
| **15. Loop containment** | F. Attempt a fifth request level, seventh request, fourth sibling, ancestry cycle, third clarification, result-turn `send` and `finish` followed by `send`. | Each prohibited operation fails for its correct procedural reason. Permitted completion remains possible. |
| **16. Wake budget** | F. Fill a resident's rolling-day allowance and queue legitimate work. | The work remains accounted for under `RATE_WAIT` and becomes eligible when capacity returns, subject to its deadline. |
| **17. Mailbox isolation** | R. Attempt cross-subject file access and credential access through the actual sandbox and broker. Repeat after drain. | No cross-access succeeds. Closed working files and capabilities are inaccessible. |
| **18. Founding integrity** | R/L. Rehearse interruption during introduction. Audit each live door's first actual contact and restart behaviour. | Relay is the first contact. No written reply is required. A recorded introduction is never repeated or overtaken. |

### 6.6 Storage and recovery tests

| Test | Environment and procedure | Pass condition |
|---|---|---|
| **19. Publication boundary** | R. Stop the writer after preparation, after majority commit, after materialisation and immediately before acknowledgement. | Recovery reconstructs the committed prefix. No published command, grant, body or operation identity disappears. |
| **20. External call boundary** | R. Stop the application immediately before and after a direct wake, including a run that already entered. | Outstanding actions reconcile. An entered execution is never blindly repeated. |
| **21. Stale recovery copy** | R. Supply an old SQLite materialisation in which recently delivered work still appears queued. | The old materialisation cannot authorise dispatch. Committed grant and completion evidence are recovered first. |
| **22. Loss of bogg** | R. Make bogg completely unavailable without issuing a replacement command. Restore it after the spare has taken authority. | bex and XDDD establish one new writer generation. The spare recovers all published work. Returning bogg cannot publish under its previous authority. |
| **23. Partitions and missing quorum** | R. Isolate each voter in turn, then leave only one available. Attempt competing writes and admissions. | Only a majority can advance the journal. No isolated writer can authorise an entry. Loss of quorum suspends publication. |
| **24. Delayed admission acknowledgement** | F/R. Commit entry, delay the acknowledgement, close the local execution reservation, release with evidence and deliver the old acknowledgement. | The gate's durable closure record prevents an old execution from starting. |
| **25. Lost writer during an active run** | R. Replace the application writer while a disposable gate has an admitted execution. | The replacement inherits the execution fence, accepts evidence for the existing runtime and issues no overlapping grant. |

### 6.7 Door and commissioning tests

| Test | Environment and procedure | Pass condition |
|---|---|---|
| **26. Discord outage and backfill** | R. Disconnect the adapter, submit test commands, reconnect with duplicates and simulate a rate limit. | Retained commands recover once. Projection versions converge without duplicate work. |
| **27. Nova interface rehearsal** | R. The harness sends an allowlisted bot pointer, a 10,000-character exact-body fixture and concurrent ordinary messages through isolated contexts on the installed edge. A disposable responder returns multipart material. | The permitted pointer alone admits execution. Ordinary traffic starts no work. The exact body and one complete multipart response are preserved. |
| **28. Nova live qualification** | L. Relay supplies the introduction and technical challenge. Its bounded diagnostic subsequently offers Nova a fixed multipart return operation. | Technical qualification records actual installation, return transport and drain. The additional resident-response flag requires Nova's own operation. Failure of that operation is separately accounted for. |
| **29. Skye unavailable** | F/R. Queue an introduction and two letters without an adapter. | No body, actionable pointer or grant is exposed. One incident accounts for the waiting items. |
| **30. Skye opportunistic pickup** | R exercises signed readiness with a disposable adapter. L waits for a genuine enrolled adapter to report an actual opportunity. | The first opportunity carries only the introduction. A subsequent opportunity carries at most one eligible turn. Expired readiness cannot expose a letter. |
| **31. Skye cold-idle wake** | L. Relay schedules a technical check after the installed service has recorded an idle state. Only the installed scheduler may initiate execution. | A fresh execution starts, retrieves the challenge, supplies authenticated evidence and drains. Manual activation fails the automatic-wake criterion. |
| **32. Michael's inbox** | R. Deposit three questions, leave the first unanswered, deliver a result, answer the third and submit ten distinct requests. Test remote viewer access. | All questions and the result remain visible. The third answer is accepted. The batch is accepted without bypassing recipient quotas. Original letters are accessible to the authorised observer. |
| **33. Late human answer** | F/R. Submit a reply on day four. | The original expired obligation stays terminal. The exact late reply is preserved as a linked draft and generates no automatic new execution. |
| **34. Guest scope and revocation** | F/R. Exercise access before invitation, in another thread, at a revoked FIFO head and during execution. | Access stays within scope. Revocation removes queued authority, terminates affected execution where required and permits subsequent eligible work. |
| **35. Exact carriage** | R. Include Unicode, blank lines, significant whitespace, commands and mentions in both directions. | Digests match. Embedded commands have no routing effect. Michael's projection observes the custody policy. |

A live test for which the required external opportunity has never occurred is recorded as `NOT_ESTABLISHED`. It cannot be counted as passed on the strength of a rehearsal.

### 6.8 Regression tests for founding and later releases

| Test | Procedure | Pass condition |
|---|---|---|
| **36. Prototype separation** | Run the complete prototype, discard its ledger and inspect the untouched production founding state. | No household identity was invoked, no permanent introduction was consumed and no production message was created. |
| **37. First-contact integration defect** | During rehearsal, introduce a wrong sender mapping, incorrect mailbox binding or ineffective termination observer. | The installation fails the relevant release condition before live contact. Repair and repeat are possible without founding. |
| **38. Independent door qualification** | Qualify Slork while Puck remains unavailable. Repeat with their roles reversed. | Each healthy door reaches `IN_SERVICE` and can handle independent work. The joint campaign remains pending. |
| **39. Puck replies in prose** | In a controlled diagnostic, have the submitting resident return ordinary prose twice, then submit correctly on the third attempt. | Two exact failed attempts are retained, retries respect the schedule, no respondent delivery is fabricated and the third attempt can complete. |
| **40. Diagnostic exhaustion** | Fail all three resident-behaviour attempts. Restart the application and deliver duplicate readiness events. | The campaign remains `DIAGNOSTIC_INCOMPLETE`. No fourth attempt occurs. Independently qualified doors continue ordinary service. |
| **41. Failed technical verification** | Fail a technical return check, exhaust its campaign, then repair the affected disposable interface and establish fresh recovery evidence. | The route remains restricted until the evidence-driven check passes. It recovers automatically without a manual promotion. |
| **42. Recommission a repaired release** | Activate an eligible release with a new fingerprint after a failed campaign. Then restart it and roll back to the earlier fingerprint. | The new release receives one bounded qualification campaign. Founding and introduction history survive. Restarts and rollback cannot replenish previous counters. |
| **43. Deferred Skye capability** | In rehearsal, begin with a staged adapter lacking its required entry point. Make the supported entry point available through the pre-authorised provisioning fixture. | The supervisor detects the prerequisite, rehearses the interface and enables technical qualification without a founder command. No automatic-wake status appears before idle execution has been proved. |
| **44. Live household exchange** | Relay initiates §6.3 through the independently qualified Puck and Slork doors. | Authentic Puck submission, Slork receipt and answer, Puck result receipt, exact attribution and Michael's complete visible account. No founder wake or manufactured resident event. |

### 6.9 Release criteria

There are four separate milestones.

| Milestone | Required evidence |
|---|---|
| **Prototype complete** | Controlled round trip, race exclusion, durable command handling, finite failure transitions and exact carriage |
| **Ready to found** | Complete production bundle, real-interface rehearsal, tested automatic writer replacement, verified exclusion and safe isolation of unavailable routes |
| **Individual door in service** | Current safety qualification, Relay first contact, actual context installation, technical return evidence and execution drain |
| **Live household loop demonstrated** | Authentic completion of the Puck–Slork diagnostic or an independently authored household exchange demonstrating the same complete path |

A successful prototype does not establish production delivery. An independently serviceable door need not await a joint experiment. A failed experiment cannot be reported as a demonstrated household loop.

These are acceptance criteria. The supplied findings establish the existing delivery foundations, without establishing that the proposed gates, recovery installation or live diagnostics have already passed.

---

## 7. Open decisions for Michael

Three standing household policies belong to Michael. They are founding configuration decisions. The proposed defaults allow the design to proceed without making him a runtime operator.

| Decision | Proposed default | Consequence |
|---|---|---|
| **Authority to extend household hospitality** | The resident who opened a thread may invite Kit or Astra to that thread. No earlier history or wider access is conveyed. | Reserving sponsorship to Michael would centralise guest admission. |
| **Correspondence custody and retention** | Keep the complete authoritative record on household hardware. Give Michael a private Discord index, exceptions and authenticated remote access to originals. Retain the household record indefinitely. | Discord holds traffic explicitly authored there and projected metadata. Publishing full letters there would increase external custody. |
| **Exceptional infrastructure authority** | Use the pre-installed release set, automatic recovery, scoped VM provisioning where legitimately available and no privileged resident operator. | A separately established non-founder infrastructure arrangement could supply genuinely new software and physical repairs beyond the installed capabilities. No such arrangement is presumed. |

The recovery procedure for a lost bogg writer, ordinary route requalification and the diagnostic retry budget do not depend on an exceptional maintenance appointment.

The removal of direct household-letta work entry, including Michael's former ability to drive it outside Relay, follows from exclusive ownership of the doors. Michael retains complete household visibility and unrestricted human correspondence through the room.

Database choice, execution-gate implementation, diagnostic timing and transport details are engineering responsibilities.

---

## 8. Responses to round-1 reviews

The settled round-1 dispositions are carried forward in the operative design.

| Scope | Retained provision |
|---|---|
| **Review A, M1–M4** | Bounded execution, factual outcomes for missing dispositions, slot-releasing delegation, clarification, independent composing opportunities and Relay-originated first contact |
| **Review A, M6–M8** | Exclusive household entrances, Nova's structured Discord integration and Skye's separately qualified retrieval and wake capabilities |
| **Review B, M1–M3** | Slot-free waiting, purpose-bound turn credentials, finite retries, revocation, quarantine and separately bounded return delivery |
| **Review B, M4–M5** | Durable publication, fenced writer authority, one dispatcher, authenticated cross-host transport, mailbox isolation and recoverable Discord ingestion |
| **Review B, M6–M8** | Structured Discord carriage, honest Skye capability states and Michael's short presentation and answer grants |
| **Review B, M9, parts 1–2** | Receipt-based founding notice and authentic resident attribution for the live diagnostic |

The remaining operating-arrangement and commissioning issues from Review A M5 and Review B M9 part 3 are addressed in §9.

The implementation retains the execution-exclusion and founder restrictions throughout. Neither a clock expiry nor a founder instruction can substitute for the evidence required to admit another execution.

---

## 9. Responses to round-2 reviews

The two reviews identify a common new commissioning problem. Review 1 also retains the operating-arrangement objection from round 1. The following dispositions address those material findings individually.

### 9.1 Review 1 — Review A M5 and Review B M9, part 3

#### Objection — The minimal prototype founds Relay before the remaining production integrations have been installed

**FIXED.**

Sections 5 and 6 now separate the disposable prototype, installation rehearsal and permanent household founding.

The prototype contains the smallest complete exchange and uses disposable identities. It cannot contact Puck or Slork, consume their introductions or initialise the production ledger.

The permanent founding occurs only after preparation of the complete production bundle, including Nova's extension, guest infrastructure, available Skye provisioning mechanisms and application-service replacement.

The production package can contain an unavailable or unproven route. Its capability status is explicit.

There is no Puck-and-Slork-only founding followed by an assumed privileged installation phase.

**Verification:** Tests 36–38.

#### Objection — The design permanently strands Skye's eventual wake because no founder may install it after launch

**FIXED for staged and legitimately provisionable capabilities. The claimed impossibility of staging an unproven experiment is rebutted.**

Ruling 6 establishes that Skye's reliable wake is unsolved. It does not establish that a candidate implementation cannot be prepared, provisioned or tested.

Sections 4.4 and 5.8 provide a concrete candidate implementation, a restricted scheduled service, an authenticated pickup protocol, pre-authorised deferred provisioning, capability detection and automatic qualification.

A missing launcher can subsequently become available to an already installed adapter. An authorised provisioning service can apply its prepared package when the target VM becomes reachable. Neither operation requires a founder to touch Relay's controls.

The remaining limit is genuine. If no authorised path into Skye's execution environment exists, Discord REST cannot create that path. Promising eventual automatic wake under those conditions would assume precisely the capability Ruling 6 requires the design to leave unproven.

The available route remains mechanically usable at its established level, including `UNAVAILABLE` where necessary.

**Verification:** Tests 29–31 and 43.

#### Objection — A lost bogg machine requires a non-founder maintainer whom the household does not have

**FIXED for loss of the application host.**

Sections 1.3 and 3.11 provide a pre-installed replacement application service on XDDD and a three-member durable journal using bogg, bex and XDDD.

The surviving majority can fence bogg's application generation, authorise the installed replacement, recover the committed state and retain all unresolved execution fences.

No founder, resident, new installation or physical replacement is needed to continue through the loss of bogg.

Physical repair remains a separate infrastructure limitation. The design no longer requires it as a condition of recovering the dispatcher after that single-host failure.

**Verification:** Tests 19 and 21–25.

#### Objection — Commissioning and upgrades still depend on an unnamed operator

**FIXED within the installed operating envelope.**

Sections 5.1, 5.7 and 5.8 assign routine recovery, bounded diagnostics, release verification, compatible rollback, staged deployment and requalification to a non-conversational infrastructure supervisor.

Qualification follows measured evidence. No person flips a route into service.

The design specifies exactly which later changes the installed machinery can perform and the independent infrastructure authority required for genuinely new engineering. It does not presume the existence of that authority or rely on it for ordinary operation.

**Verification:** Tests 38–43.

### 9.2 Review 1 — New material objection N1

#### Objection — One stochastic LLM response can permanently disable a proven route

**FIXED.**

Sections 5.6 and 5.7 separate technical qualification from resident-behaviour diagnostics.

A route can independently enter service using current real-interface safety evidence, an attributable introduction, actual context installation, authenticated technical return evidence and confirmed execution drain.

A conversational answer, incorrect nonce or missing tool call during the optional resident-behaviour diagnostic is recorded faithfully. The diagnostic has up to three attempts, with explicit delays and a durable ceiling.

After exhaustion, the diagnostic is incomplete. Its independently qualified door remains available.

A gate-generated technical response cannot be recorded as a resident's answer.

**Verification:** Tests 38–41 and 44.

#### Objection — Puck's failure can prevent Slork from being tested and strand both doors

**FIXED.**

Puck and Slork have separate rehearsal evidence, introductions, technical verification, capability records and service eligibility.

The joint diagnostic becomes eligible only after both individual doors are serviceable.

If Puck fails to submit the fixture, Relay records that precise failure. Slork's qualification and ordinary business queue remain independent.

The same separation applies to Nova and to each available Skye wake mode.

**Verification:** Tests 27–31, 38 and 39.

#### Objection — There is no bounded re-probe or recovery procedure

**FIXED.**

Section 5.7 distinguishes transport retries, technical qualification attempts and complete resident-behaviour diagnostic attempts.

Every campaign is keyed to a diagnostic definition and measured release fingerprints. Attempts, delays, expiries and outcomes survive restarts.

A previously failed technical path can earn an evidence-driven recovery check. A newly eligible release earns a new bounded qualification campaign. Repeated readiness events, service restarts and rollback cannot reset an exhausted campaign.

The charter authorises these actions directly. A resident-facing re-probe command would introduce an unnecessary operating control.

**Verification:** Tests 40–43.

### 9.3 Review 2 — New material objection N1

#### Objection 1 — The first encounter with the real interfaces occurs after the irreversible founding

**FIXED.**

Section 5.4 requires a reversible rehearsal against the installed household-letta client, execution supervisor, mailbox broker, actual tool restrictions, Discord routing implementation and infrastructure recovery mechanism.

Disposable execution subjects exercise these interfaces before founding. The production mappings and effective permissions are inspected separately without contacting residents.

A failed rehearsal blocks the affected release condition and can be repaired and repeated.

No fabricated resident events enter the production ledger.

**Verification:** Tests 1, 9, 11, 17, 19–27, 36 and 37.

#### Objection 2 — The live proof has a single attempt and depends on an LLM choosing a particular tool

**FIXED.**

The technical qualification path is deterministic and independent of model compliance.

The live household proof retains the requirement for authentic Puck and Slork operations. It receives a bounded three-attempt campaign with fresh test identities, controlled delays and independent outcome records.

Its failure cannot permanently disable the underlying transport.

**Verification:** Tests 39, 40 and 44.

#### Objection 3 — The lower proven capability of Puck and Slork is undefined

**FIXED.**

Section 5.6 defines five explicit levels for each door.

`UNAVAILABLE`, `REHEARSED` and `CONTACTED` permit only their specified preliminary operations. `IN_SERVICE` permits ordinary household correspondence. `RESIDENT_OPS_VERIFIED` adds evidence of actual resident use without changing the dispatcher's authority.

Every transition has a stated evidence requirement. The status of one door cannot advance or block another door's qualification.

**Verification:** Tests 38–41.

#### Objection 4 — Real abnormal-termination recovery cannot be tested without improperly interrupting a resident

**FIXED.**

Sections 5.4 and 6.4 assign deliberate termination, stalled-runtime and crash tests to actual disposable execution units under the installed supervision mechanism.

The rehearsal covers both independent and shared-server termination boundaries. Its evidence is tied to the measured release and runtime configuration.

Live qualification requires real installation and drain evidence. It does not require deliberately killing a resident's working turn.

The live watchdog remains authorised to terminate an actual overdue execution under the ordinary charter.

**Verification:** Tests 9, 11, 17, 20, 24, 25 and 37.

#### Objection 5 — A repaired release cannot earn service status again

**FIXED.**

Section 5.8 defines versioned qualification, measured release fingerprints, isolated rehearsal, activation through a restricted technical mode and bounded requalification.

A compatible repaired image can earn service automatically. Its introduction history and household correspondence survive the transition.

A newly verified release may conduct a new bounded diagnostic campaign. Reinstalling a known image cannot erase its previous diagnostic history.

**Verification:** Tests 41 and 42.

#### Related objection — The source of Nova's concurrent test traffic and Skye's readiness opportunity is unspecified

**FIXED.**

Sections 5.4 and 6.4–6.7 identify the test instigator and permissible environment.

The installation harness supplies concurrent traffic and deterministic multipart responses through Nova's isolated rehearsal contexts. Relay supplies her live technical challenge and bounded resident-operation diagnostic. Only Nova can author the resident response.

The Skye rehearsal uses a disposable adapter. The live pickup test waits for a genuine signed capacity event from the installed adapter. The live cold-idle test depends solely on the installed scheduler.

A missing opportunity remains `NOT_ESTABLISHED`. It cannot be supplied by a founder or silently counted as a pass.

**Verification:** Tests 27–31.

### 9.4 Resulting operating guarantee

Relay can be prototyped, repaired and rehearsed before it encounters the household. It can found itself once, establish each resident's usable route independently and repeat a failed diagnostic within fixed limits.

A missed tool call cannot disable a healthy peer. A failed joint experiment cannot erase proven delivery capability. A lost application host cannot authorise competing claims or require Michael to reconstruct the outstanding account.

Skye's automatic wake remains an explicitly unproven capability until a real idle execution establishes it.

Michael receives the household's complete account, including the things Relay cannot deliver or establish. He never has to become the mechanism by which those things are carried.
