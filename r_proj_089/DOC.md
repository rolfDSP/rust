# Two Parallel Machine-Learning Sub Agents in Rust

Documentation for `r_proj_089`

---

## Table of Contents

1. [Overview](#1-overview)
2. [Quick Start](#2-quick-start)
3. [Architecture](#3-architecture)
4. [The Machine-Learning Problem](#4-the-machine-learning-problem)
5. [Code Walkthrough](#5-code-walkthrough)
   - 5.1 [Random Number Generator](#51-random-number-generator-rng)
   - 5.2 [Dataset](#52-dataset)
   - 5.3 [The `Model` Trait](#53-the-model-trait)
   - 5.4 [Model 1: Logistic Regression](#54-model-1-logistic-regression)
   - 5.5 [Model 2: Neural Network](#55-model-2-neural-network)
   - 5.6 [Agent Messages](#56-agent-messages)
   - 5.7 [Sub Agent 1: `logistic_agent`](#57-sub-agent-1-logistic_agent)
   - 5.8 [Sub Agent 2: `neural_agent`](#58-sub-agent-2-neural_agent)
   - 5.9 [The Coordinator: `main`](#59-the-coordinator-main)
6. [The Math in Detail](#6-the-math-in-detail)
7. [Concurrency Concepts](#7-concurrency-concepts)
8. [Understanding the Output](#8-understanding-the-output)
9. [Configuration and Tuning](#9-configuration-and-tuning)
10. [Extensions](#10-extensions)
    - 10.1 [A Third Agent: k-Nearest Neighbours](#101-a-third-agent-k-nearest-neighbours)
    - 10.2 [Parallel Hyperparameter Search](#102-parallel-hyperparameter-search)
    - 10.3 [Using Real ML Crates: `linfa` and `candle`](#103-using-real-ml-crates-linfa-and-candle)
11. [Limitations and Known Caveats](#11-limitations-and-known-caveats)
12. [Troubleshooting](#12-troubleshooting)
13. [Glossary](#13-glossary)

---

## 1. Overview

This project shows how to run **several machine-learning "agents" in parallel** in Rust and
coordinate them from a central **coordinator**. It uses only the Rust standard library, so
there are no crates to download and every line of the ML math can be read.

| Role | Runs in | Job |
|---|---|---|
| **Coordinator** | main thread | Builds the data, starts the agents, collects their messages, evaluates and compares the results |
| **Sub agent 1 – "Logistic"** | its own thread | Trains a logistic-regression classifier with batch gradient descent |
| **Sub agent 2 – "NeuralNet"** | its own thread | Trains a small neural network (2 → 8 → 1) with backpropagation |

The term *agent* here means an independent worker with its own task and its own state, which
talks to the coordinator only through messages. That is the same structure used by larger
multi-agent systems (including LLM-based agents), shrunk down to something you can read in
one sitting.

**What you learn from it:**

- Starting threads with `std::thread::spawn`
- Sharing read-only data between threads with `Arc`
- Sending messages between threads with `std::sync::mpsc` channels
- Sending trait objects (`Box<dyn Model>`) across threads with the `Send` bound
- Implementing logistic regression and a neural network from scratch, including backpropagation
- Comparing models on held-out test data and combining them into an ensemble

---

## 2. Quick Start

```bash
cd /home/rolf/rust/r_proj_089

# Debug build (slower training, quicker to compile)
cargo run

# Release build (recommended – training is about 10× faster)
cargo run --release
```

Requirements: a Rust toolchain that supports **edition 2024** (Rust 1.85 or newer). The
project was tested with cargo 1.99.0.

`Cargo.toml` needs no dependencies:

```toml
[package]
name = "r_proj_089"
version = "0.1.0"
edition = "2024"

[dependencies]
```

---

## 3. Architecture

```
                  ┌──────────────────────────── main thread ─────────────────────────────┐
                  │  Coordinator                                                         │
                  │   1. create train (1000) + test (500) samples                        │
                  │   2. wrap training data in Arc                                       │
                  │   3. create mpsc channel (tx, rx)                                    │
                  │   4. spawn 2 agents, give each an Arc clone + a tx clone             │
                  │   5. drop(tx)  ← its own sender, so the loop can end                 │
                  │   6. for msg in rx { ... }   ← receives messages as they arrive      │
                  │   7. join threads, evaluate, pick winner, build ensemble            │
                  └──────────────┬──────────────────────────────────────▲────────────────┘
                                 │ Arc<Vec<Sample>> (shared, read-only) │ AgentMessage
                 ┌───────────────┴──────────┐               ┌───────────┴──────────────┐
                 ▼                          ▼               │                          │
   ┌──────────────────────────┐  ┌──────────────────────────┐                          │
   │ Thread 1: logistic_agent │  │ Thread 2: neural_agent   │                          │
   │  - LogisticRegression    │  │  - NeuralNet 2→8→1       │                          │
   │  - batch gradient descent│  │  - SGD + backprop        │                          │
   │  - sends Progress ×5     │  │  - sends Progress ×5     │──────────────────────────┘
   │  - sends Finished{model} │  │  - sends Finished{model} │
   └──────────────────────────┘  └──────────────────────────┘
```

### Lifecycle of one run

```
time ──────────────────────────────────────────────────────────────────────►
main:     [data]─[spawn A]─[spawn B]─[drop tx]─[recv recv recv ... ]─[join]─[evaluate]
agent A:                  [train ......... ][Finished]
agent B:                            [train ............................ ][Finished]
```

Both agents train **at the same time** on different CPU cores. The coordinator does not
wait for one agent before it hears from the other: it handles each message as it arrives.

### Design principles

1. **No shared mutable state.** The training data is read-only (`Arc<Vec<Sample>>`). Each
   agent owns its own model while it trains. This means no `Mutex` is needed and data races
   are impossible.
2. **Communication by message passing.** Agents never touch the coordinator's variables.
   They send `AgentMessage` values through a channel.
3. **Ownership transfer.** When an agent finishes, it *moves* its trained model into the
   message. After that the coordinator owns it, and Rust checks this at compile time.
4. **A common interface.** Both models implement `trait Model`, so the coordinator can
   evaluate them in the same way without knowing their concrete types.

---

## 4. The Machine-Learning Problem

### Task: binary classification

Each sample is a point `(x₀, x₁)` drawn uniformly from the square `[-1, 1] × [-1, 1]`.
The label is:

```
y = 1   if  x₀² + x₁² < 0.5     (inside a circle of radius √0.5 ≈ 0.707)
y = 0   otherwise
```

```
   1 ┤ 0 0 0 0 0 0 0 0 0
     │ 0 0 0 1 1 1 0 0 0
     │ 0 0 1 1 1 1 1 0 0
   0 ┤ 0 1 1 1 1 1 1 1 0
     │ 0 0 1 1 1 1 1 0 0
     │ 0 0 0 1 1 1 0 0 0
  -1 ┤ 0 0 0 0 0 0 0 0 0
     └─┬───────┬───────┬─
      -1       0       1
```

### Why this problem was chosen

The two classes **cannot be separated by a straight line**. That makes the difference
between the two agents easy to see:

- **Logistic regression** can only learn a *linear* decision boundary (a straight line in 2-D).
  It **cannot** solve this problem.
- **The neural network** has a nonlinear hidden layer, so it can learn a *curved* boundary
  that comes close to the circle.

### Class balance

The circle's area is `π · 0.5 ≈ 1.571`. The square's area is `4`. So about
**39.3 %** of the points are inside (label 1) and **60.7 %** are outside (label 0).

A model that always answers "outside" therefore already scores about 60 %. This
**majority-class baseline** matters when reading the results (see [Section 8](#8-understanding-the-output)).

### Train / test split

| Set | Size | Used for |
|---|---|---|
| Training | 1000 | Fitting the model parameters (shared with both agents) |
| Test | 500 | Final evaluation only. The agents never see it |

Both sets come from the same random generator, one after the other, so they don't overlap
and they follow the same distribution.

---

## 5. Code Walkthrough

All code is in `src/main.rs`. Line numbers refer to the current version.

### 5.1 Random Number Generator (`Rng`)

`src/main.rs:22`

```rust
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self { Rng(seed.max(1)) }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * unit
    }
}
```

- **xorshift64** is a very small, fast pseudo-random generator. It is good enough for
  making data and initialising weights, but it is **not** cryptographically secure.
- `seed.max(1)`: xorshift gets stuck at state 0 forever, so the seed must not be 0.
- `uniform`: keeps the top 53 bits (the precision of an `f64` mantissa) and divides by
  2⁵³, which gives a float in `[0, 1)`. The result is then scaled to `[lo, hi)`.
- **Determinism:** fixed seeds (`2026` for the data, `42` for the neural network) mean every
  run gives **the same results**. That makes debugging and comparisons easier.

> In a real project you would normally use the `rand` crate. It was left out here to keep
> the project free of dependencies.

### 5.2 Dataset

`src/main.rs:47`

```rust
#[derive(Clone, Copy)]
struct Sample {
    x: [f64; 2],
    y: f64, // 1.0 = inside circle, 0.0 = outside
}
```

- `[f64; 2]` is a fixed-size array stored inline, with no heap allocation per sample.
- The label is an `f64` instead of a `bool` so it can go straight into the loss and
  gradient formulas (`p - y`).
- `make_dataset(n, rng)` (`src/main.rs:52`) creates `n` random points and labels them
  with the circle rule.

### 5.3 The `Model` Trait

`src/main.rs:69`

```rust
trait Model: Send {
    fn name(&self) -> &str;
    fn predict_proba(&self, x: &[f64; 2]) -> f64;

    fn accuracy(&self, data: &[Sample]) -> f64 {
        let correct = data
            .iter()
            .filter(|s| (self.predict_proba(&s.x) >= 0.5) == (s.y == 1.0))
            .count();
        correct as f64 / data.len() as f64
    }
}
```

This trait is the contract between the agents and the coordinator.

| Item | Meaning |
|---|---|
| `: Send` | **Supertrait bound.** Every model must be safe to move to another thread. Without it, `Box<dyn Model>` could not be sent through the channel |
| `name()` | A label for printing |
| `predict_proba()` | Returns P(y = 1 \| x), a probability between 0 and 1 |
| `accuracy()` | A **default method**: every model gets it for free. A probability of 0.5 or more counts as class 1 |

Because the coordinator only ever sees `Box<dyn Model>`, you can add a new model type
without touching the coordinator's evaluation code.

### 5.4 Model 1: Logistic Regression

`src/main.rs:86`

```rust
struct LogisticRegression {
    w: [f64; 2],
    b: f64,
}

fn predict_proba(&self, x: &[f64; 2]) -> f64 {
    sigmoid(self.w[0] * x[0] + self.w[1] * x[1] + self.b)
}
```

- **3 parameters:** two weights and one bias.
- It computes a weighted sum `z = w·x + b` and passes it through the **sigmoid**
  `σ(z) = 1 / (1 + e^(−z))`, which squeezes any real number into `(0, 1)`.
- The decision boundary `σ(z) = 0.5` is the same as `z = 0`, which is the line
  `w₀x₀ + w₁x₁ + b = 0`. It is always a **straight line**.

### 5.5 Model 2: Neural Network

`src/main.rs:103`

```rust
const HIDDEN: usize = 8;

struct NeuralNet {
    w1: [[f64; 2]; HIDDEN], // input  → hidden weights (8 × 2)
    b1: [f64; HIDDEN],      // hidden biases
    w2: [f64; HIDDEN],      // hidden → output weights
    b2: f64,                // output bias
}
```

**Network layout:**

```
  input        hidden (tanh)        output (sigmoid)
   x₀ ──┬──►  h₁ ─┐
        ├──►  h₂ ─┤
        ├──►  ... ├──►  σ(Σ w2·h + b2)  ──►  p
   x₁ ──┴──►  h₈ ─┘
```

- **Parameter count:** 8·2 + 8 + 8 + 1 = **33**.
- **Initialisation** (`NeuralNet::new`): weights are random in `[-1, 1]` and biases start
  at 0. Random weights are needed for **symmetry breaking**: if every hidden neuron started
  with the same weights, they would all receive the same gradients and stay identical
  forever.
- **`forward()`** returns both the hidden activations and the output. The agent needs the
  hidden activations for backpropagation, so it would be wasteful to compute them twice.
- **Why `tanh`?** It is nonlinear and centred on zero, and its derivative is cheap to compute
  from its output: `tanh'(a) = 1 − tanh²(a)`.

**Why it can learn a circle:** each hidden neuron learns one straight line. The output
neuron combines 8 soft half-planes, and together they can form a closed, roughly circular
region, much like an octagon drawn around the circle.

### 5.6 Agent Messages

`src/main.rs:147`

```rust
enum AgentMessage {
    Progress { agent: &'static str, epoch: usize, loss: f64 },
    Finished { model: Box<dyn Model>, millis: u128 },
}
```

This enum is the **protocol** between agents and coordinator.

- `Progress` gives a status update during training. `&'static str` is used because the
  agent names are string literals, so there is nothing to allocate.
- `Finished` hands over the trained model. `Box<dyn Model>` lets one channel carry
  *different* model types. Because `Model: Send`, the whole enum is `Send` as well.

Using an enum means the coordinator's `match` must handle **every** message type. If you add
a new variant (for example `Failed { reason: String }`), the compiler will show you every
place that has to handle it.

### 5.7 Sub Agent 1: `logistic_agent`

`src/main.rs:160`

```rust
fn logistic_agent(data: Arc<Vec<Sample>>, tx: mpsc::Sender<AgentMessage>, epochs: usize)
```

**Algorithm: full-batch gradient descent**

```
for each epoch:
    gradients = 0
    for each sample:
        p   = σ(w·x + b)
        err = p − y
        accumulate gradients: err·x₀, err·x₁, err
        accumulate loss
    w ← w − lr · (gradient / n)          # one update per epoch
    every epochs/5 epochs: send Progress
send Finished(model)
```

- **Learning rate:** `lr = 0.5`
- **One update per epoch**, using the average gradient over all 1000 samples. That gives a
  smooth and stable descent.
- `let _ = tx.send(...)`: `send` only fails if the receiver has been dropped. In that case
  nobody is listening, so the agent ignores the error.

### 5.8 Sub Agent 2: `neural_agent`

`src/main.rs:194`

**Algorithm: stochastic gradient descent (SGD) with backpropagation**

```
for each epoch:
    for each sample:
        forward pass → hidden activations h, output p
        d_out = p − y                                   # error at the output
        for each hidden neuron j:
            d_hidden_j = d_out · w2_j · (1 − h_j²)      # error sent back through tanh
            w2_j  −= lr · d_out · h_j
            w1_j  −= lr · d_hidden_j · x
            b1_j  −= lr · d_hidden_j
        b2 −= lr · d_out
    every epochs/5 epochs: send Progress
send Finished(model)
```

- **Learning rate:** `lr = 0.1`
- **One update per sample** (1000 updates per epoch). Training is noisier but usually
  reaches a good result in fewer epochs.
- **Ordering detail:** `d_hidden` is computed with the *old* value of `w2[h]` before
  `w2[h]` is updated. That is the correct order for the gradient.
- The agent has its own `Rng::new(42)`, so it never shares random state with another thread.

### 5.9 The Coordinator: `main`

`src/main.rs:233`

**Step 1 – data**
```rust
let train = Arc::new(make_dataset(1000, &mut rng));
let test  = make_dataset(500, &mut rng);
```
Only the training data is wrapped in `Arc`, because only the training data is shared. The
coordinator keeps the test data to itself.

**Step 2 – channel**
```rust
let (tx, rx) = mpsc::channel::<AgentMessage>();
```
*mpsc* means **m**ulti-**p**roducer, **s**ingle-**c**onsumer: many senders, one receiver.

**Step 3 – spawning**
```rust
{
    let (data, tx) = (Arc::clone(&train), tx.clone());
    thread::spawn(move || logistic_agent(data, tx, 500))
}
```
- `Arc::clone` copies only the **pointer** and increments the reference count. The 1000
  samples are **not** copied.
- `tx.clone()` gives each agent its own sender.
- `move` moves `data` and `tx` into the thread's closure, so the thread owns them.
- The inner block `{ ... }` keeps the cloned names from clashing with the outer `tx`.

**Step 4 – `drop(tx)`**
```rust
drop(tx);
```
This line matters. `for msg in rx` ends only when **every** sender has been dropped. The
agents drop their senders when their functions return, but the coordinator still holds the
original `tx`. Without `drop(tx)` the loop would **wait forever**.

**Step 5 – receive loop**
```rust
for msg in rx {
    match msg {
        AgentMessage::Progress { agent, epoch, loss } => println!(...),
        AgentMessage::Finished { model, millis }     => models.push(model),
    }
}
```
This loop blocks until a message arrives and handles messages in the order they arrive.

**Step 6 – join**
```rust
for h in handles { h.join().expect("agent thread panicked"); }
```
By this point the threads have already finished, because they dropped their senders. `join`
waits for them to be fully cleaned up, and it **passes on panics**: if an agent panicked,
the coordinator fails loudly instead of quietly missing a model.

**Step 7 – evaluation, winner, ensemble**
- Each model's accuracy on the **test set**.
- The winner is chosen with `max_by(... total_cmp ...)`. `f64` does not implement `Ord`
  because of NaN, so `total_cmp` supplies a total ordering.
- **Ensemble:** the average of both models' probabilities, then the 0.5 threshold.
- A few example predictions from the winner.

---

## 6. The Math in Detail

### 6.1 Sigmoid

```
σ(z) = 1 / (1 + e^(−z))          σ'(z) = σ(z) · (1 − σ(z))
```

| z | σ(z) |
|---|---|
| −5 | 0.007 |
| 0 | 0.5 |
| +5 | 0.993 |

### 6.2 Binary cross-entropy (log loss)

```
L(p, y) = −[ y · ln(p) + (1 − y) · ln(1 − p) ]
```

- If y = 1, the loss is `−ln(p)`. It is near 0 when p ≈ 1 and grows without limit as p → 0.
- If y = 0, the loss is `−ln(1 − p)`.
- The code clamps `p` to `[1e-12, 1 − 1e-12]` so it never computes `ln(0) = −∞`.

**Reference values:**

| Loss | Meaning |
|---|---|
| 0.693 (= ln 2) | Always predicting p = 0.5, i.e. knowing nothing |
| ≈ 0.67 | Always predicting the class ratio (≈ 0.39) — the best a "constant" model can do |
| < 0.1 | Confident and mostly correct |

### 6.3 Why the gradient is simply `p − y`

For logistic output with cross-entropy loss, the chain rule simplifies nicely:

```
∂L/∂p = (p − y) / (p · (1 − p))
∂p/∂z = p · (1 − p)
─────────────────────────────
∂L/∂z = p − y
```

This is why both agents start their gradient calculation with `err = p - y` /
`d_out = p - y`.

### 6.4 Logistic regression gradients

With `z = w₀x₀ + w₁x₁ + b`:

```
∂L/∂w₀ = (p − y) · x₀
∂L/∂w₁ = (p − y) · x₁
∂L/∂b  = (p − y)
```

Averaged over all `n` samples and scaled by the learning rate, these give the update.

### 6.5 Neural network backpropagation

Forward:
```
a_j = w1_j · x + b1_j          (pre-activation of hidden neuron j)
h_j = tanh(a_j)
z   = Σ_j w2_j · h_j + b2
p   = σ(z)
```

Backward:
```
δ_out = ∂L/∂z = p − y

∂L/∂w2_j = δ_out · h_j
∂L/∂b2   = δ_out

δ_j      = ∂L/∂a_j = δ_out · w2_j · (1 − h_j²)

∂L/∂w1_j = δ_j · x
∂L/∂b1_j = δ_j
```

Each line matches one line in the inner loop of `neural_agent`.

### 6.6 Batch GD vs. SGD

| | Batch GD (agent 1) | SGD (agent 2) |
|---|---|---|
| Updates per epoch | 1 | 1000 |
| Gradient noise | none | high |
| Loss curve | smooth, monotone | jumpy (see epoch 400 in the output) |
| Cost per update | high | low |
| Can escape shallow local minima | rarely | more often, thanks to the noise |

---

## 7. Concurrency Concepts

### 7.1 `Arc<T>` – Atomically Reference Counted

- Lets several threads **own** the same heap data.
- `Arc::clone` atomically increments a counter. When the last `Arc` is dropped, the data is
  freed.
- Gives **shared, read-only** access. To change shared data you would need
  `Arc<Mutex<T>>` or `Arc<RwLock<T>>`, which this design avoids on purpose.
- `Rc<T>` would **not** compile here because it isn't `Send`. The compiler stops the mistake.

### 7.2 `mpsc` channels

| Property | Value |
|---|---|
| Producers | many (`Sender` is `Clone`) |
| Consumer | one (`Receiver` is not `Clone`) |
| Buffer | unbounded (`channel()`). Use `sync_channel(n)` for a bounded buffer with back-pressure |
| Order | FIFO per sender. Messages from different senders interleave |
| Termination | `recv()` returns `Err`, and `for` loops end, once **all** senders are dropped |

### 7.3 `Send` and `Sync`

- **`Send`:** the value can be *moved* to another thread.
- **`Sync`:** a `&T` can be *shared* between threads.
- `Arc<T>` is `Send` only if `T: Send + Sync`. `Vec<Sample>` qualifies.
- `Box<dyn Model>` is `Send` only because of the `Model: Send` supertrait bound.
- The compiler checks all of this. **A data race in this program would not compile.**

### 7.4 `move` closures

`thread::spawn` requires a `'static` closure, so the closure can't borrow anything from
`main`'s stack frame. `move` gives the closure ownership of `data` and `tx`.

### 7.5 Why threads and not `async`?

ML training is **CPU-bound**: pure computation with no waiting on I/O. OS threads run on
separate cores at the same time. `async`/`tokio` is designed for **I/O-bound** work
(network, files) and would bring no benefit here. If an agent had to call a web API (for
example an LLM), `async` would be the better tool.

### 7.6 Alternative: `thread::scope`

Since Rust 1.63 you can borrow data from the stack in threads without `Arc`:

```rust
let train = make_dataset(1000, &mut rng);
thread::scope(|s| {
    s.spawn(|| { /* use &train directly */ });
    s.spawn(|| { /* use &train directly */ });
}); // all scoped threads are joined here automatically
```

This is simpler when the threads don't need to outlive the current function. The project
uses `Arc` because it is the more general pattern and shows the ownership model more clearly.

### 7.7 Alternative: `rayon`

To run *many* similar jobs (for example 50 hyperparameter settings), the `rayon` crate's
thread pool is a good fit:

```rust
use rayon::prelude::*;
let results: Vec<_> = configs.par_iter().map(|cfg| train(cfg)).collect();
```

---

## 8. Understanding the Output

Typical output of `cargo run --release`:

```
Coordinator: starting 2 sub agents on 1000 training samples...

  [ Logistic] epoch  100  loss = 0.6748
  [ Logistic] epoch  200  loss = 0.6748
  [ Logistic] epoch  300  loss = 0.6748
  [ Logistic] epoch  400  loss = 0.6748
  [ Logistic] epoch  500  loss = 0.6748
  [ Logistic] finished in 10 ms
  [NeuralNet] epoch  100  loss = 0.0711
  [NeuralNet] epoch  200  loss = 0.0446
  [NeuralNet] epoch  300  loss = 0.0435
  [NeuralNet] epoch  400  loss = 0.0552
  [NeuralNet] epoch  500  loss = 0.0405
  [NeuralNet] finished in 59 ms

Coordinator: evaluation on 500 unseen test samples
   Logistic: accuracy = 60.4 %
  NeuralNet: accuracy = 96.2 %

  Winner: NeuralNet
  Ensemble (average of both): accuracy = 96.2 %
```

### Reading it line by line

**Message order.** Logistic regression finishes so fast (about 10 ms) that its messages may
all arrive before the neural network's. With heavier workloads, or in debug mode, you'll see
the two agents' lines **interleave**, which shows they really run in parallel.

**Logistic loss stuck at 0.6748.** This is **expected**, not a bug. The data is symmetric
around the origin, so no straight line helps. The best the model can do is set `w ≈ 0` and
learn only the bias, i.e. predict the class ratio (≈ 39 %) everywhere. Its loss is the
"constant model" value from [Section 6.2](#62-binary-cross-entropy-log-loss).

**Logistic accuracy 60.4 %.** This is the **majority-class baseline** (≈ 60.7 % outside)
from [Section 4](#class-balance). The model has learned to answer "outside" every time.
**Always compare accuracy against the baseline:** 60 % sounds acceptable but here it means
the model learned nothing.

**Neural network loss 0.07 → 0.04, with a bump at epoch 400.** The loss falls steadily.
The bump is normal SGD noise: one update per sample means the parameters jitter.

**Neural network accuracy 96.2 %** on data it has never seen. The remaining errors are
points very close to the circle's edge.

**Ensemble = 96.2 %.** Averaging only helps when the models are good in *different* ways.
Here, logistic regression outputs about 0.39 everywhere, so the average
`(p_nn + 0.39) / 2` crosses 0.5 at almost exactly the same places as `p_nn` alone. The
ensemble adds nothing, which is itself a useful lesson: **an ensemble is only as good as the
variety among its members.**

**Example predictions.** `(0, 0)` and `(0.5, 0.3)` are inside (0.25 + 0.09 = 0.34 < 0.5).
`(0.9, 0.9)` is clearly outside. `(-0.2, 0.6)` gives 0.04 + 0.36 = 0.40 < 0.5, so it is
inside but near the edge, hence the lower confidence of about 91 %.

---

## 9. Configuration and Tuning

All settings are constants or literals in `src/main.rs`.

| Setting | Location | Default | Effect of changing it |
|---|---|---|---|
| Training samples | `make_dataset(1000, …)` in `main` | 1000 | More data: better generalisation, slower epochs |
| Test samples | `make_dataset(500, …)` in `main` | 500 | More samples: a more reliable accuracy estimate |
| Data seed | `Rng::new(2026)` in `main` | 2026 | A different dataset |
| Circle radius² | `< 0.5` in `make_dataset` | 0.5 | Changes the class balance (0.5 is roughly 39/61) |
| Epochs | `logistic_agent(data, tx, 500)` / `neural_agent(..., 500)` | 500 | More epochs: lower training loss, risk of overfitting. **Must be ≥ 5** (see §11) |
| Logistic LR | `let lr = 0.5;` | 0.5 | Too high: oscillation. Too low: slow convergence |
| NN LR | `let lr = 0.1;` | 0.1 | Too high (> 0.5): divergence or NaN. Too low: slow |
| Hidden neurons | `const HIDDEN: usize = 8;` | 8 | 2–3 is often too few for a circle. 16–32 gives a smoother boundary |
| NN init seed | `Rng::new(42)` in `neural_agent` | 42 | A different starting point. Some seeds train better than others |

### Experiments to try

1. **Make it linearly separable.** Change the label rule to `x[0] + x[1] > 0`. Now logistic
   regression also reaches about 100 %, and it trains faster than the network.
2. **Fewer hidden neurons.** Set `HIDDEN = 2`. Two lines cannot enclose a circle, so
   accuracy drops noticeably.
3. **Feature engineering.** Give logistic regression the features `x₀²` and `x₁²` instead of
   `x₀, x₁`. The circle then becomes linearly separable in the new feature space, and the
   linear model reaches about 100 %. This is the idea behind kernel methods.
4. **Debug vs. release.** Compare the `finished in … ms` times of `cargo run` and
   `cargo run --release`.

---

## 10. Extensions

### 10.1 A Third Agent: k-Nearest Neighbours

k-NN does no training at all. It stores the data and, for a query point, takes a majority
vote among the `k` closest training points. Add this code to `src/main.rs`:

```rust
struct Knn {
    data: Arc<Vec<Sample>>,
    k: usize,
}

impl Model for Knn {
    fn name(&self) -> &str {
        "kNN"
    }
    fn predict_proba(&self, x: &[f64; 2]) -> f64 {
        let mut dists: Vec<(f64, f64)> = self
            .data
            .iter()
            .map(|s| {
                let (dx, dy) = (s.x[0] - x[0], s.x[1] - x[1]);
                (dx * dx + dy * dy, s.y)
            })
            .collect();
        // Partially sort so the k smallest distances come first: O(n) instead of O(n log n)
        dists.select_nth_unstable_by(self.k - 1, |a, b| a.0.total_cmp(&b.0));
        dists[..self.k].iter().map(|d| d.1).sum::<f64>() / self.k as f64
    }
}

fn knn_agent(data: Arc<Vec<Sample>>, tx: mpsc::Sender<AgentMessage>, k: usize) {
    let start = Instant::now();
    let _ = tx.send(AgentMessage::Finished {
        model: Box::new(Knn { data, k }),
        millis: start.elapsed().as_millis(),
    });
}
```

And in `main`, add a third entry to `handles`:

```rust
{
    let (data, tx) = (Arc::clone(&train), tx.clone());
    thread::spawn(move || knn_agent(data, tx, 7))
},
```

`Knn` holds an `Arc` and is therefore `Send`, so it satisfies `Model: Send` with no changes.
Expect about 95 % accuracy. Because k-NN makes *different* mistakes from the neural network,
the ensemble may now actually help.

Use an odd `k` (5, 7, 9) to avoid ties. Note that k-NN's cost moves to prediction time:
each prediction scans all 1000 training points.

### 10.2 Parallel Hyperparameter Search

The same agent pattern can try several settings at once and let the coordinator pick the
best one. Below is a sketch using `thread::scope`, so no `Arc` is needed. It assumes
`neural_agent` is changed to accept `lr` and `hidden` parameters. A configurable `HIDDEN`
requires `Vec<f64>` instead of fixed-size arrays, or a const-generic
`NeuralNet<const H: usize>`.

```rust
let configs = [(0.01, 4), (0.05, 8), (0.1, 8), (0.1, 16), (0.3, 16)];

let results: Vec<(f64, usize, f64)> = thread::scope(|s| {
    let handles: Vec<_> = configs
        .iter()
        .map(|&(lr, hidden)| {
            let train = &train;
            s.spawn(move || {
                let model = train_nn(train, lr, hidden, 500); // your training function
                (lr, hidden, model.accuracy(&validation))
            })
        })
        .collect();
    handles.into_iter().map(|h| h.join().unwrap()).collect()
});

let best = results.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
println!("best: lr={} hidden={} acc={:.1}%", best.0, best.1, best.2 * 100.0);
```

> **Important:** choose hyperparameters on a separate **validation** set, not on the test
> set. Otherwise the test accuracy becomes optimistically biased. A common split is
> 70 % train, 15 % validation, 15 % test.

### 10.3 Using Real ML Crates: `linfa` and `candle`

The hand-written math is good for learning. For real work, use well-tested libraries.

> The snippets below are **sketches**. Crate APIs change between versions, so check them
> against the documentation for the version you install (`docs.rs/linfa`,
> `docs.rs/candle-core`). The `candle-cookbook` folder next to this project has working
> candle examples.

#### `linfa` – classical ML (similar to scikit-learn)

```toml
[dependencies]
linfa = "0.7"
linfa-logistic = "0.7"
ndarray = "0.15"
```

```rust
use linfa::prelude::*;
use linfa_logistic::LogisticRegression;
use ndarray::{Array1, Array2};

fn linfa_logistic(train: &[Sample]) -> impl Fn(&[f64; 2]) -> bool {
    let x = Array2::from_shape_fn((train.len(), 2), |(i, j)| train[i].x[j]);
    let y: Array1<bool> = train.iter().map(|s| s.y == 1.0).collect();
    let dataset = Dataset::new(x, y);

    let model = LogisticRegression::default()
        .max_iterations(200)
        .fit(&dataset)
        .expect("training failed");

    move |p| {
        let q = Array2::from_shape_vec((1, 2), p.to_vec()).unwrap();
        model.predict(&q)[0]
    }
}
```

`linfa` also offers SVMs (`linfa-svm`), decision trees (`linfa-trees`), k-means
(`linfa-clustering`) and more. With an RBF-kernel SVM, the circle problem is easy.

#### `candle` – deep learning (by Hugging Face)

```toml
[dependencies]
candle-core = "0.8"
candle-nn = "0.8"
```

```rust
use candle_core::{DType, Device, Tensor};
use candle_nn::{linear, loss, AdamW, Linear, Module, Optimizer, ParamsAdamW, VarBuilder, VarMap};

struct Mlp { l1: Linear, l2: Linear }

impl Mlp {
    fn new(vb: VarBuilder) -> candle_core::Result<Self> {
        Ok(Self { l1: linear(2, 16, vb.pp("l1"))?, l2: linear(16, 1, vb.pp("l2"))? })
    }
    fn forward(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        self.l2.forward(&self.l1.forward(x)?.tanh()?) // returns logits
    }
}

fn candle_agent(train: &[Sample]) -> candle_core::Result<Mlp> {
    let dev = Device::Cpu; // or Device::new_cuda(0)? for a GPU
    let xs: Vec<f32> = train.iter().flat_map(|s| [s.x[0] as f32, s.x[1] as f32]).collect();
    let ys: Vec<f32> = train.iter().map(|s| s.y as f32).collect();
    let x = Tensor::from_vec(xs, (train.len(), 2), &dev)?;
    let y = Tensor::from_vec(ys, (train.len(), 1), &dev)?;

    let varmap = VarMap::new();
    let vb = VarBuilder::from_varmap(&varmap, DType::F32, &dev);
    let model = Mlp::new(vb)?;
    let mut opt = AdamW::new(varmap.all_vars(), ParamsAdamW { lr: 0.01, ..Default::default() })?;

    for _epoch in 0..500 {
        let logits = model.forward(&x)?;
        let l = loss::binary_cross_entropy_with_logit(&logits, &y)?;
        opt.backward_step(&l)?; // automatic differentiation, no hand-written backprop
    }
    Ok(model)
}
```

Main differences from the hand-written version:

- **Automatic differentiation:** `backward_step` computes all the gradients for you.
- **Tensors:** operations run on whole batches at once and are vectorised.
- **AdamW optimiser:** adaptive learning rates, usually more robust than plain SGD.
- **GPU support:** switch `Device::Cpu` to CUDA (see `r_proj_*` folders with CUDA examples).

Either crate fits into the agent architecture unchanged. Wrap the trained model in a struct,
implement `Model` for it, and send it as `Box<dyn Model>`. One catch: `Model` requires
`Send`. Candle tensors are `Send`, but check this for any other library you wrap.

#### Other ideas

- **Agents that talk to each other:** give the coordinator a `Sender` back to each agent,
  for example to send "stop early, the other agent is already at 99 %".
- **Early stopping:** an agent stops when the validation loss hasn't improved for N epochs.
- **Cancellation:** a shared `Arc<AtomicBool>` stop flag that agents check every epoch.
- **Federated learning:** each agent trains on a *different* slice of the data, and the
  coordinator averages their weights each round.
- **LLM agents:** the same coordinator/sub-agent pattern is used with LLM APIs, where each
  sub agent is an async task that calls a model. For that you would switch to `tokio` and
  `tokio::sync::mpsc`.

---

## 11. Limitations and Known Caveats

| Issue | Details | Fix |
|---|---|---|
| **Panic if `epochs < 5`** | `epoch % (epochs / 5)` divides by zero when `epochs / 5 == 0` | Use `let every = (epochs / 5).max(1);` |
| **Accuracy computed repeatedly** | `max_by` calls `accuracy()` again for each comparison, and accuracy is also computed for printing | Compute accuracies once and store them in a `Vec<(name, acc)>` |
| **No validation set** | The winner is chosen on test data, which is fine for a demo but biased in practice | Add a validation split (see §10.2) |
| **Fixed 2-D input** | `[f64; 2]` is hard-coded | Use `Vec<f64>` / `ndarray`, or a const generic `[f64; D]` |
| **No data shuffling in SGD** | The neural network visits samples in the same order each epoch | Shuffle indices each epoch (Fisher–Yates with `Rng`) |
| **No feature scaling** | Not needed here because the inputs are already in [-1, 1], but real data often needs it | Standardise to mean 0, standard deviation 1 |
| **Unbounded channel** | A very chatty agent could fill memory if the coordinator is slow | Use `mpsc::sync_channel(n)` |
| **Agent errors** | Agents can't report failures, only panic | Add `AgentMessage::Failed { agent, reason }` |
| **Not cryptographically random** | xorshift is fine for ML, not for security | Use `rand` / `getrandom` where it matters |

---

## 12. Troubleshooting

### rust-analyzer shows "cannot index into a value of type `[f64; 2]`" (E0608)

The editor may report errors such as

```
cannot index into a value of type `[f64; 2]` [E0608] (rust-analyzer)
```

while `cargo build` and `cargo run` **succeed**. This is a **false positive from
rust-analyzer**, not a problem in the code. Indexing arrays is standard Rust. It usually
means rust-analyzer hasn't loaded the standard library sources correctly. Common fixes:

1. Make sure the standard library sources are installed:
   ```bash
   rustup component add rust-src
   ```
2. Restart the language server. In VS Code: *Command Palette → "rust-analyzer: Restart server"*.
   In RustRover/IntelliJ, use *File → Invalidate Caches / Restart*.
3. Make sure the editor's rust-analyzer uses the same toolchain as `cargo`. This matters with
   WSL in particular: the editor must run rust-analyzer *inside* WSL (VS Code: the
   "WSL" remote extension).
4. Update rust-analyzer. An older version may not fully support edition 2024 with a newer
   toolchain.

The compiler is the final authority. If `cargo build` shows no errors, the code is correct.

### The program waits forever and never prints the evaluation

Someone removed `drop(tx);` from `main`. See [Section 5.9, Step 4](#59-the-coordinator-main).

### `NaN` loss in the neural network

The learning rate is too high and the weights blew up. Lower `lr` (for example to 0.05).

### Logistic accuracy is "only" 60 %

That is expected for this dataset. See [Section 8](#8-understanding-the-output).

### Training is slow

Use `cargo run --release`. Debug builds don't optimise floating-point loops.

### "`Rc<...>` cannot be sent between threads safely"

You used `Rc` instead of `Arc`. Use `Arc` for data shared between threads.

---

## 13. Glossary

| Term | Meaning |
|---|---|
| **Agent** | An independent worker with its own state and task that talks only through messages |
| **Coordinator** | The central component that starts agents, collects their results and decides what to do with them |
| **Epoch** | One full pass over the training data |
| **Learning rate (lr)** | The step size of a gradient-descent update |
| **Loss** | A number measuring how wrong the predictions are. Training tries to make it small |
| **Gradient** | The vector of partial derivatives of the loss with respect to the parameters, pointing "uphill" |
| **Gradient descent** | Repeatedly stepping the parameters against the gradient |
| **SGD** | Stochastic gradient descent: an update after every sample (or mini-batch) |
| **Backpropagation** | Using the chain rule to compute the gradients of all network layers, from the output back to the input |
| **Sigmoid / tanh** | Nonlinear "squashing" functions with outputs in (0, 1) and (−1, 1) |
| **Decision boundary** | The set of points where the model's prediction flips between classes |
| **Linearly separable** | Classes that can be split by a straight line (or hyperplane) |
| **Overfitting** | Fitting the training data so closely that performance on new data gets worse |
| **Baseline** | The score of a trivial model (for example "always predict the majority class"). Real models must beat it |
| **Ensemble** | Combining several models' predictions, for example by averaging |
| **Hyperparameter** | A setting chosen before training (lr, epochs, hidden size), not learned |
| **`Arc`** | Atomically reference-counted pointer for shared ownership across threads |
| **`mpsc`** | Multi-producer, single-consumer channel |
| **`Send` / `Sync`** | Marker traits: safe to move to / share between threads |
| **Trait object** | `dyn Trait`: a value used only through a trait, with its concrete type erased |
