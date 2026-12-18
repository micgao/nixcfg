# nixos/ai

NixOS modules for the household AI stack on XDDD: the Letta household server
and its backend sync, Tally the household relay, Puck's and Slork's doors and
jobs, the Stoop client, Open WebUI, and Ollama. Everything is declared as
system units that run independently of a desktop login. Secrets and runtime
state live outside the Nix store, in the declared persistent directories.
