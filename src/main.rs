use serde::Deserialize;
use std::collections::HashMap;
use tokio::task;

const TOTAL_CAPITAL: f64 = 50_000.0;
const MIN_ROI: f64 = 0.25; 
const KELLY_FRACTION: f64 = 0.5; 
const RESALE_FEE: f64 = 0.10;

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct MarketData {
    events: Vec<Event>,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct Event {
    event_id: String,
    name: String,
    days_to_event: f64,
    primary_availability: Vec<PrimaryAvailability>,
    sales_data: SalesData,
    current_highest_bids: Vec<CurrentBid>,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct PrimaryAvailability {
    section: String,
    pct_available: f64,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct SalesData {
    section_level: Vec<SectionSales>,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct SectionSales {
    section: String,
    atp: f64,
    daily_volume: f64,
    total_qty: f64,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct CurrentBid {
    section: String,
    bid_price: f64,
    split_qty: i32,
}

#[allow(dead_code)]
#[derive(Debug)]
struct TradeDecision {
    event_id: String,
    section: String,
    action: String,
    bid_price: f64,
    target_sell_price: f64,
    max_capital_allocation: f64,
    tickets_to_acquire: i32,
    target_split: i32,
    reason: String,
}

fn normalize_section(raw: &str) -> String {
    let text = raw.to_lowercase().replace(['-', '.', ','], " ");
    let words: Vec<&str> = text.split_whitespace().map(|w| match w {
        "sec" => "section",
        "fl" => "floor",
        "orch" => "orchestra",
        "mezz" => "mezzanine",
        "gen" => "general",
        "adm" | "admiss" => "admission",
        _ => w,
    }).collect();
    words.join(" ")
}

//takes ownership of a single event and returns a vector of decisions.
fn evaluate_event(event: Event) -> Vec<TradeDecision> {
    let mut local_decisions: Vec<TradeDecision> = Vec::new();

    let mut primary_map: HashMap<String, f64> = HashMap::new();
    for pa in &event.primary_availability {
        primary_map.insert(normalize_section(&pa.section), pa.pct_available);
    }

    let mut bids_map: HashMap<String, f64> = HashMap::new();
    for bid in &event.current_highest_bids {
        bids_map.insert(normalize_section(&bid.section), bid.bid_price);
    }

    for section_data in &event.sales_data.section_level {
        let section = normalize_section(&section_data.section);
        //availabilty check
        let pct_avail = *primary_map.get(&section).unwrap_or(&100.0);
        if pct_avail > 0.0 {
            local_decisions.push(TradeDecision {
                event_id: event.event_id.clone(),
                section: section.clone(),
                action: "PASS".to_string(),
                bid_price: 0.0,
                target_sell_price: 0.0,
                max_capital_allocation: 0.0,
                tickets_to_acquire: 0,
                target_split: 0,
                reason: format!("Primary not sold out ({}%).", pct_avail),
            });
            continue;
        }
        //pricing check
        let true_value = section_data.atp;
        let net_sell_price = true_value * (1.0 - RESALE_FEE);
        let max_acceptable_bid = net_sell_price / (1.0 + MIN_ROI);
        let current_market_bid = *bids_map.get(&section).unwrap_or(&0.0);
        
        let final_bid = if current_market_bid == 0.0 {
            net_sell_price / 1.40
        } else if max_acceptable_bid > current_market_bid {
            current_market_bid + 1.0
        } else {
            local_decisions.push(TradeDecision {
                event_id: event.event_id.clone(),
                section: section.clone(),
                action: "PASS".to_string(),
                bid_price: 0.0,
                target_sell_price: 0.0,
                max_capital_allocation: 0.0,
                tickets_to_acquire: 0,
                target_split: 0,
                reason: "Market bid exceeds net margin limit.".to_string(),
            });
            continue;
        };

        // kelly criterion calculation
        let expected_clearance = section_data.daily_volume * event.days_to_event;
        let clearance_ratio = expected_clearance / section_data.total_qty.max(1.0);
        let win_probability = 0.5 + (0.4 * clearance_ratio.min(1.0)); 
        
        let b = (net_sell_price - final_bid) / final_bid;
        let kelly_f = win_probability - ((1.0 - win_probability) / b);

        if kelly_f <= 0.0 {
            local_decisions.push(TradeDecision {
                event_id: event.event_id.clone(),
                section: section.clone(),
                action: "PASS".to_string(),
                bid_price: 0.0,
                target_sell_price: 0.0,
                max_capital_allocation: 0.0,
                tickets_to_acquire: 0,
                target_split: 0,
                reason: "Negative Kelly Edge.".to_string(),
            });
            continue;
        }

        let market_split = event.current_highest_bids.iter()
            .find(|b| normalize_section(&b.section) == section)
            .map(|b| b.split_qty)
            .unwrap_or(2); 

        let enforced_split = if market_split == 4 { 4 } else { 2 };
        let alloc_pct = (kelly_f * KELLY_FRACTION).min(0.15); 
        let max_capital = TOTAL_CAPITAL * alloc_pct;
        let raw_tickets_to_buy = (max_capital / final_bid).floor() as i32;
        let tickets_to_buy = raw_tickets_to_buy - (raw_tickets_to_buy % enforced_split);

        if tickets_to_buy == 0 {
            continue;
        }

        local_decisions.push(TradeDecision {
            event_id: event.event_id.clone(),
            section,
            action: "BID".to_string(),
            bid_price: final_bid,
            target_sell_price: true_value,
            max_capital_allocation: final_bid * tickets_to_buy as f64,
            tickets_to_acquire: tickets_to_buy,
            target_split: enforced_split,
            reason: "+EV. Net spread cleared.".to_string(),
        });
    }

    local_decisions
}

//ASYNC SCHEDULER
#[tokio::main]
async fn main() {
    let raw_json = tokio::fs::read_to_string("events.json").await.unwrap_or_else(|_| "{}".to_string());
    let market_data: MarketData = serde_json::from_str(&raw_json).expect("Failed to parse JSON");
    let mut task_handles = Vec::new();

    for event in market_data.events {
        let handle = tokio::spawn(async move {
            evaluate_event(event)
        });
        task_handles.push(handle);
    }

    let mut master_decisions = Vec::new();
    for handle in task_handles {
        if let Ok(decisions) = handle.await {
            master_decisions.extend(decisions);
        }
    }

    //output formatting
    println!("{:<10} | {:<20} | {:<6} | {:<8} | {:<8} | {:<10} | {:<4} | {}", 
        "EVENT", "SECTION (NORM)", "ACTION", "BID", "TARGET", "MAX CAP", "QTY", "REASON"
    );
    println!("{:-<110}", "-");
    
    for d in master_decisions {
        println!("{:<10} | {:<20} | {:<6} | ${:<7.2} | ${:<7.2} | ${:<9.2} | {:<4} | {}", 
            d.event_id, d.section, d.action, d.bid_price, d.target_sell_price, d.max_capital_allocation, d.tickets_to_acquire, d.reason
        );
    }
}

