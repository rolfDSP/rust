//! Two parallel "sub agents" doing machine learning, coordinated by a main agent.
//!
//! Task: binary classification of 2-D points – is a point inside a circle?
//!
//! * Agent "Logistic" trains a logistic-regression model (linear decision boundary).
//! * Agent "NeuralNet" trains a small neural network (1 hidden layer, nonlinear).
//!
//! Both agents run in their own OS thread, share the (read-only) training data via `Arc`,
//! and report progress and their final model to the coordinator through an `mpsc` channel.
//! The coordinator evaluates both models on unseen test data, picks the winner and also
//! builds a simple ensemble (averaged probabilities).
//!
//! Only the Rust standard library is used – no external crates.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Instant;

// ---------------------------------------------------------------------------
// Tiny deterministic random number generator (xorshift), so we need no crates
// ---------------------------------------------------------------------------
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// Uniform float in [lo, hi)
    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * unit
    }
}

// ---------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Sample {
    x: [f64; 2],
    y: f64, // label: 1.0 = inside circle, 0.0 = outside
}

fn make_dataset(n: usize, rng: &mut Rng) -> Vec<Sample> {
    (0..n)
        .map(|_| {
            let x = [rng.uniform(-1.0, 1.0), rng.uniform(-1.0, 1.0)];
            let inside = x[0] * x[0] + x[1] * x[1] < 0.5;
            Sample { x, y: if inside { 1.0 } else { 0.0 } }
        })
        .collect()
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

// ---------------------------------------------------------------------------
// A common interface for every trained model
// ---------------------------------------------------------------------------
trait Model: Send {
    fn name(&self) -> &str;
    /// Probability that the point belongs to class 1
    fn predict_proba(&self, x: &[f64; 2]) -> f64;

    fn accuracy(&self, data: &[Sample]) -> f64 {
        let correct = data
            .iter()
            .filter(|s| (self.predict_proba(&s.x) >= 0.5) == (s.y == 1.0))
            .count();
        correct as f64 / data.len() as f64
    }
}

// ---------------------------------------------------------------------------
// Model 1: Logistic regression
// ---------------------------------------------------------------------------
struct LogisticRegression {
    w: [f64; 2],
    b: f64,
}

impl Model for LogisticRegression {
    fn name(&self) -> &str {
        "Logistic"
    }
    fn predict_proba(&self, x: &[f64; 2]) -> f64 {
        sigmoid(self.w[0] * x[0] + self.w[1] * x[1] + self.b)
    }
}

// ---------------------------------------------------------------------------
// Model 2: Neural network  2 -> H (tanh) -> 1 (sigmoid)
// ---------------------------------------------------------------------------
const HIDDEN: usize = 8;

struct NeuralNet {
    w1: [[f64; 2]; HIDDEN],
    b1: [f64; HIDDEN],
    w2: [f64; HIDDEN],
    b2: f64,
}

impl NeuralNet {
    fn new(rng: &mut Rng) -> Self {
        let mut w1 = [[0.0; 2]; HIDDEN];
        let mut w2 = [0.0; HIDDEN];
        for h in 0..HIDDEN {
            w1[h] = [rng.uniform(-1.0, 1.0), rng.uniform(-1.0, 1.0)];
            w2[h] = rng.uniform(-1.0, 1.0);
        }
        NeuralNet { w1, b1: [0.0; HIDDEN], w2, b2: 0.0 }
    }

    /// Forward pass, returning hidden activations and output probability
    fn forward(&self, x: &[f64; 2]) -> ([f64; HIDDEN], f64) {
        let mut hidden = [0.0; HIDDEN];
        let mut z = self.b2;
        for h in 0..HIDDEN {
            hidden[h] = (self.w1[h][0] * x[0] + self.w1[h][1] * x[1] + self.b1[h]).tanh();
            z += self.w2[h] * hidden[h];
        }
        (hidden, sigmoid(z))
    }
}

impl Model for NeuralNet {
    fn name(&self) -> &str {
        "NeuralNet"
    }
    fn predict_proba(&self, x: &[f64; 2]) -> f64 {
        self.forward(x).1
    }
}

// ---------------------------------------------------------------------------
// Messages that sub agents send to the coordinator
// ---------------------------------------------------------------------------
enum AgentMessage {
    Progress { agent: &'static str, epoch: usize, loss: f64 },
    Finished { model: Box<dyn Model>, millis: u128 },
}

fn log_loss(p: f64, y: f64) -> f64 {
    let p = p.clamp(1e-12, 1.0 - 1e-12);
    -(y * p.ln() + (1.0 - y) * (1.0 - p).ln())
}

// ---------------------------------------------------------------------------
// Sub agent 1: trains logistic regression with gradient descent
// ---------------------------------------------------------------------------
fn logistic_agent(data: Arc<Vec<Sample>>, tx: mpsc::Sender<AgentMessage>, epochs: usize) {
    let start = Instant::now();
    let mut m = LogisticRegression { w: [0.0; 2], b: 0.0 };
    let lr = 0.5;
    let n = data.len() as f64;

    for epoch in 1..=epochs {
        let (mut gw0, mut gw1, mut gb, mut loss) = (0.0, 0.0, 0.0, 0.0);
        for s in data.iter() {
            let p = m.predict_proba(&s.x);
            let err = p - s.y; // derivative of log loss w.r.t. z
            gw0 += err * s.x[0];
            gw1 += err * s.x[1];
            gb += err;
            loss += log_loss(p, s.y);
        }
        m.w[0] -= lr * gw0 / n;
        m.w[1] -= lr * gw1 / n;
        m.b -= lr * gb / n;

        if epoch % (epochs / 5) == 0 {
            let _ = tx.send(AgentMessage::Progress { agent: "Logistic", epoch, loss: loss / n });
        }
    }

    let _ = tx.send(AgentMessage::Finished {
        model: Box::new(m),
        millis: start.elapsed().as_millis(),
    });
}

// ---------------------------------------------------------------------------
// Sub agent 2: trains the neural network with backpropagation (SGD)
// ---------------------------------------------------------------------------
fn neural_agent(data: Arc<Vec<Sample>>, tx: mpsc::Sender<AgentMessage>, epochs: usize) {
    let start = Instant::now();
    let mut rng = Rng::new(42);
    let mut net = NeuralNet::new(&mut rng);
    let lr = 0.1;
    let n = data.len() as f64;

    for epoch in 1..=epochs {
        let mut loss = 0.0;
        for s in data.iter() {
            let (hidden, p) = net.forward(&s.x);
            loss += log_loss(p, s.y);

            // Backpropagation
            let d_out = p - s.y; // dLoss/dz at the output
            for h in 0..HIDDEN {
                let d_hidden = d_out * net.w2[h] * (1.0 - hidden[h] * hidden[h]); // tanh'
                net.w2[h] -= lr * d_out * hidden[h];
                net.w1[h][0] -= lr * d_hidden * s.x[0];
                net.w1[h][1] -= lr * d_hidden * s.x[1];
                net.b1[h] -= lr * d_hidden;
            }
            net.b2 -= lr * d_out;
        }

        if epoch % (epochs / 5) == 0 {
            let _ = tx.send(AgentMessage::Progress { agent: "NeuralNet", epoch, loss: loss / n });
        }
    }

    let _ = tx.send(AgentMessage::Finished {
        model: Box::new(net),
        millis: start.elapsed().as_millis(),
    });
}

// ---------------------------------------------------------------------------
// Coordinator (main agent)
// ---------------------------------------------------------------------------
fn main() {
    let mut rng = Rng::new(2026);
    let train = Arc::new(make_dataset(1000, &mut rng));
    let test = make_dataset(500, &mut rng);

    println!("Coordinator: starting 2 sub agents on {} training samples...\n", train.len());

    let (tx, rx) = mpsc::channel::<AgentMessage>();

    // Spawn the two sub agents in parallel
    let handles = vec![
        {
            let (data, tx) = (Arc::clone(&train), tx.clone());
            thread::spawn(move || logistic_agent(data, tx, 500))
        },
        {
            let (data, tx) = (Arc::clone(&train), tx.clone());
            thread::spawn(move || neural_agent(data, tx, 500))
        },
    ];
    drop(tx); // so the receiver loop ends once both agents are done

    // Receive messages as they arrive (interleaved, since agents run concurrently)
    let mut models: Vec<Box<dyn Model>> = Vec::new();
    for msg in rx {
        match msg {
            AgentMessage::Progress { agent, epoch, loss } => {
                println!("  [{agent:>9}] epoch {epoch:>4}  loss = {loss:.4}");
            }
            AgentMessage::Finished { model, millis } => {
                println!("  [{:>9}] finished in {millis} ms", model.name());
                models.push(model);
            }
        }
    }
    for h in handles {
        h.join().expect("agent thread panicked");
    }

    // Evaluate on unseen test data
    println!("\nCoordinator: evaluation on {} unseen test samples", test.len());
    for m in &models {
        println!("  {:>9}: accuracy = {:.1} %", m.name(), 100.0 * m.accuracy(&test));
    }

    let best = models
        .iter()
        .max_by(|a, b| a.accuracy(&test).total_cmp(&b.accuracy(&test)))
        .unwrap();
    println!("\n  Winner: {}", best.name());

    // Simple ensemble: average the probabilities of both agents
    let ensemble_correct = test
        .iter()
        .filter(|s| {
            let p = models.iter().map(|m| m.predict_proba(&s.x)).sum::<f64>() / models.len() as f64;
            (p >= 0.5) == (s.y == 1.0)
        })
        .count();
    println!(
        "  Ensemble (average of both): accuracy = {:.1} %",
        100.0 * ensemble_correct as f64 / test.len() as f64
    );

    // A few example predictions
    println!("\nCoordinator: sample predictions by the winner");
    for p in [[0.0, 0.0], [0.5, 0.3], [0.9, 0.9], [-0.2, 0.6]] {
        let prob = best.predict_proba(&p);
        println!(
            "  point ({:>5.2}, {:>5.2}) -> {:>5.1} % inside circle",
            p[0],
            p[1],
            100.0 * prob
        );
    }
}
