mod thiagonents;
mod runtime;

use thiagonents::*;           // brings two_plus_two + two_plus_twoProps into scope
use fake_leptos_macros::view;
use runtime::{Signal, Effect};

fn main() {
    // view! expands to: two_plus_two(two_plus_twoProps { ..Default::default() })
    let result = view! { <two_plus_two /> };
    println!("result: {result}");
    let v = view! { <Greeting name="World" /> };
    println!("{v}");

    let v = view! { <Greeting name="Leptos" style={Some("color:red".to_string())} /> };
    println!("{v}");

    // ── runtime demo ──────────────────────────────────────────────────────────
    // Signal::clone() is cheap — both `count` and `c` point to the same inner data.
    // The effect captures `c`; we keep `count` to call set() outside the closure.
    let count = Signal::new(0); //// craete the dinamic value and the vec of subscribers.
    let c = count.clone();
    let _e = Effect::new(move || println!("count = {}", c.get())); //// receive the closure and make the EffectInner, 
    // ^                                        ////define the value of the effect, run the effect and return the Effect struct with the inner.
    // |                                        //// the .run() put the effect on the global CURRENT_OBSERVER, call the f function to register the 
    // |                                        ////subscription and then remove the effect from the global CURRENT_OBSERVER.
    // |                                        
    // | prints "count = 0" immediately — first run registers the dependency

    count.set(1);   //// get the new value and switch for the old one, then iterate over all the subscribers, 
                ////upgrade the weak reference to a strong one (if the effect is still alive) and run it.
    
    // prints "count = 1"
    count.set(2);   // prints "count = 2"
/*
┌───────────┬────────────────┬─────────────────────────┬──────────────────────────────────────────────────────────┐
│ Primitive │ Holds a value? │      Triggered by       │                         Purpose                          │
├───────────┼────────────────┼─────────────────────────┼──────────────────────────────────────────────────────────┤
│ Signal    │ yes            │ manual .set()           │ the source — state itself                                │
├───────────┼────────────────┼─────────────────────────┼──────────────────────────────────────────────────────────┤
│ Effect    │ no             │ automatic (signal       │ run a closure for its side effects (logging, DOM         │
│           │                │ changes)                │ updates)                                                 │
├───────────┼────────────────┼─────────────────────────┼──────────────────────────────────────────────────────────┤
│ Memo      │ yes (derived)  │ automatic (signal       │ a computed value — both observer and source; only        │
│           │                │ changes)                │ notifies if the result actually changed                  │
├───────────┼────────────────┼─────────────────────────┼──────────────────────────────────────────────────────────┤
│ Resource  │ yes (async     │ automatic (signal       │ re-run an async fetch when a dependency changes          │
│           │ result)        │ changes)                │                                                          │
├───────────┼────────────────┼─────────────────────────┼──────────────────────────────────────────────────────────┤
│ Action    │ yes (async     │ manual dispatch (e.g.   │ fire an async operation on demand — NOT auto-tracked     │
│           │ result)        │ button click)           │                                                          │
└───────────┴────────────────┴────────────────────────────────────────────────────────────────────────────────────┘
So: Effect and Resource fit your framing — clue updates. Memo is the odd one out youdidn't list: it's a signal derived from othepattern — it's imperative, dispatched by user
code, not by the reactive graph.

Yes, Signal can be used completely alone. lent.set(5); println!("{}", count.get()); works fine with zero effects — it's just inert stas don't need observers to be useful; they're
the thing observers react to.
 */


}
