# See docs/features.md#reaper-on-wayland
{
  reaper,
  swell-wayland,
}:
reaper.overrideAttrs (old: {
  pname = "reaper-wayland";
  postInstall = (old.postInstall or "") + ''
    install -m755 ${swell-wayland}/lib/libSwell.so $out/opt/REAPER/libSwell.so
  '';
  passthru = (old.passthru or { }) // {
    inherit (swell-wayland) colorTheme;
  };
})
