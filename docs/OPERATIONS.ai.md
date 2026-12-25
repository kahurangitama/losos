## Store
```bash
rg -n 'features store|fw-emu:|fw-debug:' Makefile
rg -n 'http_get|http_poll|http_stop' os/ vendor/ tools/ -g '*.rs'
cargo test -p sc-store && cargo test -p sc-https
(cd tools/sim && cargo test --test store)
```

## RAM Boot
```bash
cargo test -p sc-ramboot --target aarch64-apple-darwin
(cd tools/debug && python3 -m unittest test_ram)
rg -n 'BASE|CAPACITY|WINDOW|IDLE|TOTAL' os/ramboot/src/lib.rs tools/debug/ram.py
rg -n '@00090c14|@00090bd4' vendor/ergo/e281/re/ps.S
make check-release
```

## Caviar
```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test -p sc-abi -p sc-kernel -p sc-appmgr -p mkapp -p sc-lzma -p sc-store
cargo test -p dev-sim --test e2e
rg -n 'intent_open|resource_read|resource_size' os apps   # чи з'явилися інтенти
rg -n '_arena|_stack_size' vendor/ergo/e281/*.x           # розміри пам'яті
```
