//! PROTOTYPE, throwaway: compares the planner search variants on the layout
//! of docs/planner-search-handoff.md. Not to be committed.

use brickrail_core::simulation::ControlCommand;
use brickrail_core::simulation::planner::{SearchOptions, SearchStats, prototype};
use brickrail_core::stored::{decode_layout, decode_state};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

fn variants(cap: usize) -> Vec<(&'static str, SearchOptions)> {
    let o = |goal, astar, matching| SearchOptions {
        goal_from_positions: goal,
        ordered_by_remaining_distance: astar,
        matching_bound: matching,
        estimate_weight_percent: 100,
        escalate: false,
        cost_state_cap: cap,
        position_state_cap: std::env::var("POSCAP")
            .map(|c| c.parse().unwrap())
            .unwrap_or(2_000_000),
    };
    let budget = std::env::var("BUDGET")
        .map(|c| c.parse().unwrap())
        .unwrap_or(5_000);
    let all = vec![
        ("old", o(false, false, false)),
        ("goal", o(true, false, false)),
        ("astar", o(false, true, false)),
        ("both", o(true, true, false)),
        ("both+m", o(true, true, true)),
        (
            "w125",
            SearchOptions {
                estimate_weight_percent: 125,
                ..o(true, true, true)
            },
        ),
        (
            "w150",
            SearchOptions {
                estimate_weight_percent: 150,
                ..o(true, true, true)
            },
        ),
        (
            "w200",
            SearchOptions {
                estimate_weight_percent: 200,
                ..o(true, true, true)
            },
        ),
        (
            "w300",
            SearchOptions {
                estimate_weight_percent: 300,
                ..o(true, true, true)
            },
        ),
        (
            "esc",
            SearchOptions {
                escalate: true,
                cost_state_cap: budget,
                ..o(true, true, true)
            },
        ),
    ];
    let only = std::env::var("ONLY").unwrap_or_default();
    all.into_iter()
        .filter(|(name, _)| only.is_empty() || only.split(',').any(|o| o == *name))
        .collect()
}

pub fn summarize(names: &[&str], records: &[Vec<SearchStats>]) {
    let passes: Vec<_> = records.iter().filter(|r| r[0].moving > 0).collect();
    eprintln!("passes with a moving train: {}", passes.len());
    eprintln!(
        "{:>6} {:>10} {:>9} {:>9} {:>9} {:>7} {:>9} {:>7} {:>10} {:>9}",
        "", "sum states", "median", "p99", "max", "capped", "pos max", "poscap", "sum ms", "max ms"
    );
    for (v, name) in names.iter().enumerate() {
        let mut states: Vec<usize> = passes.iter().map(|r| r[v].cost_states).collect();
        states.sort_unstable();
        let micros: Vec<u128> = passes.iter().map(|r| r[v].micros).collect();
        eprintln!(
            "{:>6} {:>10} {:>9} {:>9} {:>9} {:>7} {:>9} {:>7} {:>10.1} {:>9.1}",
            name,
            states.iter().sum::<usize>(),
            states[states.len() / 2],
            states[states.len() * 99 / 100],
            states[states.len() - 1],
            passes.iter().filter(|r| r[v].cost_capped).count(),
            passes.iter().map(|r| r[v].position_states).max().unwrap(),
            passes.iter().filter(|r| r[v].position_capped).count(),
            micros.iter().sum::<u128>() as f64 / 1000.0,
            *micros.iter().max().unwrap() as f64 / 1000.0,
        );
    }
    // Against the first variant, where both ran to their end: how much
    // costlier each variant's solutions are.
    for (v, name) in names.iter().enumerate().skip(1) {
        let both: Vec<_> = passes
            .iter()
            .filter(|r| !r[0].cost_capped && !r[v].cost_capped && r[0].cost > 0)
            .collect();
        let ratio = |r: &&&Vec<SearchStats>| r[v].cost as f64 / r[0].cost as f64;
        let costlier = both.iter().filter(|r| r[v].cost > r[0].cost).count();
        let fewer = both.iter().filter(|r| r[v].arrived < r[0].arrived).count();
        let worst = both.iter().map(ratio).fold(1.0, f64::max);
        let mean = both.iter().map(ratio).sum::<f64>() / both.len().max(1) as f64;
        eprintln!(
            "{name} against {}: {} passes compared, {costlier} costlier, {fewer} with fewer arrivals, mean cost ratio {mean:.3}, worst {worst:.3}",
            names[0],
            both.len()
        );
    }
    // Every variant that ran to its end must agree on arrivals and cost.
    let mut disagreements = 0;
    for r in &passes {
        let done: Vec<&SearchStats> = r
            .iter()
            .zip(names)
            .filter(|(s, name)| !s.cost_capped && !name.starts_with('w'))
            .map(|(s, _)| s)
            .collect();
        if done.is_empty() {
            continue;
        }
        if done
            .iter()
            .any(|s| (s.arrived, s.cost) != (done[0].arrived, done[0].cost))
        {
            disagreements += 1;
            if disagreements <= 5 {
                eprintln!("DISAGREE: {r:?}");
            }
        }
    }
    eprintln!("passes where finished variants disagree on arrivals or cost: {disagreements}");
    for (v, name) in names.iter().enumerate() {
        let mut by_weight = std::collections::BTreeMap::new();
        for r in &passes {
            *by_weight
                .entry((r[v].weight, r[v].cost_capped))
                .or_insert(0) += 1;
        }
        eprintln!("{name}: passes by (weight, capped): {by_weight:?}");
    }
    let unserved = passes
        .iter()
        .filter(|r| r.last().unwrap().goal < r[0].moving)
        .count();
    eprintln!("passes where not every moving train can arrive: {unserved}");
    let loose = passes
        .iter()
        .filter(|r| r.last().unwrap().goal < r.last().unwrap().matching)
        .count();
    eprintln!("of those, passes where the matching allows more than can arrive: {loose}");
    let slowest = passes
        .iter()
        .max_by_key(|r| r.last().unwrap().micros)
        .unwrap();
    eprintln!("slowest pass: {:?}", slowest.last().unwrap());
    let hardest = passes
        .iter()
        .max_by_key(|r| r.last().unwrap().cost_states)
        .unwrap();
    eprintln!("hardest pass for the last variant:");
    for (v, name) in names.iter().enumerate() {
        eprintln!("  {name}: {:?}", hardest[v]);
    }
}

#[test]
fn repro() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/planner-search-handoff/"
    );
    let name = "bridge_and_layers_trains";
    let read = |part: &str| std::fs::read_to_string(format!("{dir}{name}.{part}.json")).unwrap();
    // TRAINS above three puts copies of train 0 into free blocks.
    let train_count: usize = std::env::var("TRAINS")
        .map(|c| c.parse().unwrap())
        .unwrap_or(3);
    let homes = [
        "7,6,0|EW..9,6,0|EW",
        "7,7,0|EW..9,7,0|EW",
        "13,4,0|EW..15,4,0|EW",
        "7,8,0|EW..9,8,0|EW",
        "12,6,0|EW..14,6,0|EW",
        "17,8,0|NS..17,10,0|NS",
        "12,7,0|EW..14,7,0|EW",
        "18,8,0|NS..18,10,0|NS",
    ];
    let mut saved: serde_json::Value = serde_json::from_str(&read("saved")).unwrap();
    let mut recorded: serde_json::Value = serde_json::from_str(&read("state")).unwrap();
    for extra in 3..train_count {
        let home = homes[extra - 3];
        let mut train = saved["layout"]["trains"]["0"].clone();
        train["name"] = format!("Train {}", extra + 1).into();
        train["home"]["block"] = home.into();
        saved["layout"]["trains"][extra.to_string()] = train;
        let mut placed = recorded["state"]["trains"]["0"].clone();
        placed["block"] = home.into();
        recorded["state"]["trains"][extra.to_string()] = placed;
    }
    let layout = decode_layout(&saved.to_string()).unwrap();
    let state = decode_state(&recorded.to_string()).unwrap();
    let trains: Vec<_> = layout.trains.keys().copied().collect();
    let cap = std::env::var("CAP")
        .map(|c| c.parse().unwrap())
        .unwrap_or(50_000);
    let steps = std::env::var("STEPS")
        .map(|c| c.parse().unwrap())
        .unwrap_or(20_000);
    let variants = variants(cap);
    let names: Vec<&str> = variants.iter().map(|v| v.0).collect();
    *prototype::VARIANTS.lock().unwrap() = variants;
    let mut h = Harness::with_persistent_state(layout, state);
    for &train in &trains {
        h.command(ControlCommand::StartStrategy { train }).unwrap();
    }
    for _ in 0..steps {
        h.advance_by(Duration::from_millis(100));
    }
    summarize(&names, &prototype::RECORDS.lock().unwrap());
    use brickrail_core::simulation::StateEvent;
    let destinations = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::SetPlan { plan: Some(_), .. }))
        .count();
    let legs = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    eprintln!(
        "committing {}: {destinations} destinations given, {legs} legs driven",
        names.last().unwrap()
    );
}
