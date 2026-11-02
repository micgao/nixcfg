#!@shell@
home=${T3CODE_HOME:-}
prev=
for arg in "$@"; do
  case $prev in --base-dir) home=$arg ;; esac
  case $arg in --base-dir=*) home=${arg#--base-dir=} ;; esac
  prev=$arg
done
home=${home:-$HOME/.t3}

link=$home/runtime/versions/@version@
if [ "$(@coreutils@/bin/readlink "$link")" != @runtime@ ]; then
  @coreutils@/bin/mkdir -p "$home/runtime/versions"
  @coreutils@/bin/rm -rf "$link"
  @coreutils@/bin/ln -s @runtime@ "$link"
fi

exec @t3@ "$@"
