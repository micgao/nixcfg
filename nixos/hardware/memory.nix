{
  zramSwap = {
    enable = true;
    memoryPercent = 50;
    priority = 100;
  };

  # See docs/features.md#memory
  services.earlyoom = {
    enable = true;
    extraArgs = [
      "--prefer"
      "^(nix|nix-daemon)$"
      "--avoid"
      "^(Hyprland|systemd|systemd-.*|sshd)$"
    ];
  };
}
