BIN := ./target/release/hanoy
DATA := measurements.txt
WARMUP := 1
RUNS := 3

.PHONY: bench build warm

# Build, warm the page cache, then benchmark the release binary.
bench: build warm
	hyperfine -w $(WARMUP) -r $(RUNS) $(BIN)

build:
	cargo build --release

# Pull the data file into the OS page cache so the benchmark is CPU-bound,
# not gated on disk I/O.
warm:
	cat $(DATA) > /dev/null
