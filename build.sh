#!/bin/bash
set -e

targets=(
  i686-pc-windows-gnu
  x86_64-pc-windows-gnu
  x86_64-unknown-linux-gnu
)

for target in "${targets[@]}"; do
  echo "Building for $target"
  cargo build --target "$target" --release
done

echo ""
echo "✓ Сборка завершена!"
echo ""
echo "Бинарники находятся в:"
echo "  - target/i686-pc-windows-gnu/release/md-reader.exe (Windows 32-bit)"
echo "  - target/x86_64-pc-windows-gnu/release/md-reader.exe (Windows 64-bit)"
echo "  - target/x86_64-unknown-linux-gnu/release/md-reader (Linux 64-bit)"
