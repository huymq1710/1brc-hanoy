# 1brc-hanoy

How quickly 1 billion rows from a text file can be aggregated with Rust

> The One Billion Row Challenge: https://github.com/gunnarmorling/1brc

## Preparation

### One Billion Row Data Set
```bash
git clone https://github.com/gunnarmorling/1brc.git
cd 1brc
javac -d target/classes src/main/java/dev/morling/onebrc/CreateMeasurements.java
java -cp target/classes dev.morling.onebrc.CreateMeasurements 1000000000
```

```bash
head -3 measurements.txt
Edinburgh;8.1
Hong Kong;20.1
Abéché;20.4
```

### Test in EC2

#### One-time setup:

In personal Macbook
```bash
make provision   # install toolchain on a fresh Ubuntu EC2
make push_data   # upload measurements.txt (~14GB, resumable)
```

#### Each run:

```bash
make sync        # push code changes to EC2
```

SSH to EC2:
```bash
make ssh

ubuntu@ip-172-31-8-86:~/1brc-hanoy$ make bench      #   hyperfine benchmark
```

### Samply in personal Macbook

```bash
cargo build --release

samply record ./target/release/hanoy
```

## Results
Go to `fish` shell

```bash
> cargo build --release

> time cargo r --release
```
