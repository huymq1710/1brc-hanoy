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

## Results

```bash
> cargo build --release

> time cargo r --release
```
