# 1brc-hanoy
> My live-streaming: [7 Hours of Extreme Rust Optimization](https://www.youtube.com/watch?v=cYY6UV06lzw&t=24303s), 
to see how quickly 1 billion rows can be aggregated in Rust

![intro.png](images/intro.png)

## Preparation
One Billion Row Data Set
```bash
git clone https://github.com/gunnarmorling/1brc.git
cd 1brc
javac -d target/classes src/main/java/dev/morling/onebrc/CreateMeasurements.java
java -cp target/classes dev.morling.onebrc.CreateMeasurements 1000000000
```

## Result
```bash
qmac@lymG6H0JK2CJR ~/D/G/r/1brc-hanoy (presentation)> cargo build --release &&
 hyperfine --warmup 1 --runs 3 --output null './target/release/hanoy'

Benchmark 1: ./target/release/hanoy
  Time (mean ± σ):     2.102 s ±  0.091 s                                                                
```

### Run in MacBook
```bash
# In `fish` shell
> cargo build --release
> time cargo r --release
```

```bash
# For tuning
cargo build --release
samply record ./target/release/hanoy
```

### Run in EC2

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

### Techniques
![hanoy-1-14.png](images/hanoy-1-14.png)

### Ref
[20260802-live-streaming.excalidraw](20260802-live-streaming.excalidraw)
