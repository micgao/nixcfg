# nixos/ai

Declare the household jobs as system units so the backend, heartbeats and
letters run independently of a desktop login. Ollama has a separate user unit.

Puck's jobs skip a fire when their scripts are missing from the household
checkout. Slork's heartbeat checks for her prompt in memfs. Its client scripts
live in `/srv/goodfellow/repos/slork-door`, which must also be available for
the packaged wrappers to work.
