# Secondary Market Arbitrage Engine

## Overview
This repository contains a low-latency, algorithmic execution engine built in Rust for the secondary live-event ticket market. 

Unlike retail-level ticket bots that rely on basic rules and static pricing, this engine treats live event tickets as strictly expiring, illiquid derivatives. It is designed to identify structural mispricing, forecast decay, and programmatically deploy capital using quantitative risk management frameworks.

## System Architecture & Decision Logic

The core execution loop processes events sequentially, evaluating every section against a strict quantitative matrix before capital is allocated. The logic is broken down into four distinct phases:

### 1. Market Selection
The engine refuses to engage with artificial secondary premiums.
* **Decision:** The engine explicitly rejects any market where primary inventory (`pct_available > 0.0`) still exists. 
* **Why:** Buying on the secondary market when the primary box office is wide open exposes the portfolio to immediate supply shocks. The engine outputs a `PASS` to protect capital until the event is genuinely sold out.

### 2. Target Pricing
Sellers' asking prices are heavily influenced by emotion and sunk-cost fallacies. The engine ignores them.
* **Decision:** Target sell prices are anchored exclusively to third-party realized sales data (Average Transaction Price / ATP).
* **Margin Floors:** Bids are strictly capped by a `MIN_ROI` constant (25%).
* **Top-of-Book Supremacy:** If the engine's `max_acceptable_bid` allows for it, it does not bid its maximum. It evaluates the `current_highest_bid` (the competing market maker) and places a bid exactly **$1.00 higher**. This guarantees top-of-book placement while maximizing the spread. If the competitor's bid exceeds the 25% margin floor, the engine passes, avoiding margin-crushing bidding wars.

### 3. Capital Sizing
Capital allocation is dynamically scaled based on the calculated edge, preventing volumetric shocks.
* **Win Probability:** Calculated using the asset's specific sales velocity (`daily_volume` $\times$ `days_to_event` / `total_qty`).
* **Decision:** Position sizing is determined by the Kelly Criterion. 
$$f^* = \frac{p(b+1)-1}{b}$$
* **Constraint:** The engine applies a Half-Kelly fraction (`KELLY_FRACTION = 0.5`) and strictly caps maximum exposure at 15% of the total portfolio (`TOTAL_CAPITAL`) per section to prevent concentration risk. If the Kelly equation yields a negative value, the trade is rejected.

### 4. Lot-Sizing Constraints
Odd-lots (singles and 3-packs) carry massive liquidity penalties in the live event space because attendees travel in groups.
* **Decision:** The engine actively mirrors order book depth by parsing the competitor's `split_qty`. It defaults to pairs (2) but will match 4-packs if the market dictates it.
* **Constraint:** Capital allocations are subjected to modulo arithmetic (`raw_tickets_to_buy % enforced_split`). The engine aggressively truncates raw allocations to the nearest optimal lot size.
* This ensures the execution algorithm never purchases an "orphan" ticket (a single), which would drag down the blended ROI of the entire position.

## Technical Implementation

* **Language:** Built in Rust for memory-safe, microsecond-latency execution, allowing the engine to beat high-level languages in primary market race conditions.
* **Asynchronous Runtime (Tokio):** The execution loop is completely non-blocking. It utilizes Tokio's work-stealing scheduler to spawn ultra-lightweight green threads (tokio::spawn) for every event payload, allowing the system to scale and evaluate hundreds of disjointed markets simultaneously.
* **Data Ingestion:** Utilizes `serde` to efficiently deserialize massive, nested JSON payloads. Unused schema fields are intentionally ignored via `#[allow(dead_code)]` to maintain a zero-overhead execution path.

## Quick Start

1. Ensure Rust and Cargo are installed.
2. Place your market data payload in the root directory and name it `events.json`.
3. Run the execution engine:
   ```bash
   cargo run

# Gemini Link(AI)
https://gemini.google.com/share/31e895bfac14

