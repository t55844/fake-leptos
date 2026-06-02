// ── CRATE ROLE ────────────────────────────────────────────────────────────────
// Proc-macro crates are a special kind of Rust library.
// They run at *compile time* and operate on the program's own source code.
// Their output is new source code that replaces (or extends) what you wrote.
//
// This crate needs to provide two macros:
//   #[component]  →  attribute macro — sits on top of a function and transforms it
//   view!         →  function-like macro — receives JSX tokens and rewrites them
//
// ── CRATES YOU WILL NEED ──────────────────────────────────────────────────────
//   `syn`
//       Parses a raw TokenStream into a typed Rust AST.
//       Think of it as the "read" phase. Key types you'll use:
//         ItemFn       — a parsed function (name, params, body, return type)
//         FnArg        — one argument of a function; variant Typed holds pat + ty
//         Ident        — an identifier (function name, field name, etc.)
//         Expr         — any Rust expression
//         LitStr       — a string literal "like this"
//         Token![<]    — a specific punctuation token, via the Token! macro
//         ParseStream  — the cursor you read from inside a Parse impl
//
//   `quote`
//       The inverse of syn — turns structured data back into tokens.
//       Think of it as the "write" phase.
//       quote! { ... } is like format! but for code; #variable splices a value in.
//
//   `proc-macro2`
//       syn and quote use proc_macro2::TokenStream internally.
//       Your exported fns receive proc_macro::TokenStream (the compiler's type).
//       You'll call .into() to convert between them at the entry/exit points.
//
// ── HOW A PROC MACRO WORKS ────────────────────────────────────────────────────
//   The compiler calls your function with the annotated code as a TokenStream.
//   Your function returns a new TokenStream that replaces what was there.
//   The new tokens are compiled as if you had written them by hand.

use proc_macro::TokenStream;

// ── WHAT IS INSIDE A TokenStream ─────────────────────────────────────────────
// A TokenStream is a flat sequence of TokenTree values.
// TokenTree has exactly four variants — every piece of Rust source maps to one:
//
//   Ident(ident)    → an identifier or keyword
//                     examples:  fn   pub   Greeting   String   Option
//
//   Punct(punct)    → a single punctuation character
//                     examples:  (  )  {  }  :  ,  <  >  -  &  _
//                     punct.spacing() → Spacing::Joint  (next char is glued, e.g. `-` in `->`)
//                                     → Spacing::Alone  (standalone)
//
//   Literal(lit)    → a literal value
//                     examples:  "hello"   42   3.14
//
//   Group(group)    → a delimited block that wraps its own inner TokenStream
//                     group.delimiter() → Delimiter::Parenthesis  for (...)
//                                       → Delimiter::Brace        for {...}
//                                       → Delimiter::Bracket      for [...]
//                     group.stream()    → the inner TokenStream; recurse into it
//
// KEY: println! inside a proc macro runs at *compile time*.
// The output appears in your terminal during `cargo build`, not at runtime.
// This is the primary inspection tool before you start transforming anything.

fn print_tokens(stream: &TokenStream, depth: usize) {
    let pad = "  ".repeat(depth);
    for tree in stream.clone() {
        match tree {
            proc_macro::TokenTree::Ident(ident) =>
                println!("{pad}Ident    {ident}"),
            proc_macro::TokenTree::Punct(punct) =>
                println!("{pad}Punct    {:?}  ({:?})", punct.as_char(), punct.spacing()),
            proc_macro::TokenTree::Literal(lit) =>
                println!("{pad}Literal  {lit}"),
            proc_macro::TokenTree::Group(group) => {
                println!("{pad}Group    {:?}  contains:", group.delimiter());
                print_tokens(&group.stream(), depth + 1);
            }
        }
    }
}

fn swap_plus_star(stream: &TokenStream) -> TokenStream{
    
    let tok_in = stream.clone();
    let tok_out = tok_in.into_iter().map(|tree| match tree{
        proc_macro::TokenTree::Punct(p) if p.as_char() == '+' => 
            proc_macro::TokenTree::Punct(proc_macro::Punct::new('*', p.spacing())),
        other => other,
    }).collect();
    tok_out
}

// ── REBUILDING A TokenStream ──────────────────────────────────────────────────
// Your mental model is correct:
//   stream.into_iter().map(|tree| ...).collect::<TokenStream>()
//
// TokenStream implements FromIterator<TokenTree>, so .collect() reassembles
// the modified trees back into a valid stream the compiler will accept.
//
// The trap: Groups are opaque at the top level.
// The '+' inside `fn two_plus_two() { 2 + 3 }` lives inside a Group(Brace).
// A flat .map() over the top-level stream never opens that group — it only sees:
//   Ident fn  |  Ident two_plus_two  |  Group(Parenthesis)  |  ...  |  Group(Brace)
// You need to recurse into every Group, transform its inner stream, and build a new Group.
//
// Constructing new tokens:
//   proc_macro::Punct::new(char, spacing)          ← new punctuation character
//   proc_macro::Group::new(delimiter, TokenStream)  ← new group with a new inner stream

fn replace_plus_with_star(stream: TokenStream) -> TokenStream {
    stream
        .into_iter()
        .map(|tree| match tree {
            // Found a '+' at this level — replace with '*', keep same spacing
            proc_macro::TokenTree::Punct(ref p) if p.as_char() == '+' =>
                proc_macro::TokenTree::Punct(proc_macro::Punct::new('*', p.spacing())),
            // A Group wraps its own inner stream — must recurse or we miss nested tokens
            proc_macro::TokenTree::Group(ref g) =>
                proc_macro::TokenTree::Group(
                    proc_macro::Group::new(g.delimiter(), replace_plus_with_star(g.stream()))
                ),
            // Everything else passes through unchanged
            other => other,
        })
        .collect()
}

// Uncomment imports as you need them:
// use syn::{parse_macro_input, ItemFn, FnArg, PatType, Ident, Expr, LitStr, Token};
// use syn::{braced, parse::{Parse, ParseStream}};
// use quote::quote;

// ── #[component] ──────────────────────────────────────────────────────────────
//
// Goal: transform this —
//   #[component]
//   pub fn Greeting(name: String, style: Option<String>) -> View { ... }
//
// into this —
//   pub struct GreetingProps { pub name: String, pub style: Option<String> }
//   pub fn Greeting(props: GreetingProps) -> View {
//       let GreetingProps { name, style } = props;
//       ...original body...
//   }
//
// Steps to implement:
//   1. Parse `item` as an ItemFn:
//        let func = parse_macro_input!(item as ItemFn);
//
//   2. Pull out what you need from ItemFn:
//        func.sig.ident   → function name; append "Props" to get struct name
//        func.vis         → visibility to put on both struct and function
//        func.sig.output  → return type to preserve on the function
//        func.block       → body to keep unchanged
//        func.sig.inputs  → iterator of FnArg; filter for FnArg::Typed(pat_type)
//          pat_type.pat   → parameter name (what becomes the struct field name)
//          pat_type.ty    → parameter type (what becomes the struct field type)
//
//   3. Generate output with quote!:
//        #[derive(Default)]   ← needed so view! can use ..Default::default()
//        pub struct #props_name { pub #field: #type, ... }
//
//        #[allow(non_snake_case)]   ← components are PascalCase by convention
//        pub fn #name(props: #props_name) #return_type {
//            let #props_name { #fields... } = props;
//            #body
//        }
//
//   Note on Default: Option<T> defaults to None (good for optional props).
//   Required non-Option fields also get a Default ("" for String, 0 for i32).
//   Real Leptos avoids this with `typed-builder` — missing required props
//   become a compile error at the call site, not a silent wrong value.

#[proc_macro_attribute]
pub fn component(_attr: TokenStream, item: TokenStream) -> TokenStream {
    // placeholder — passes the function through unchanged until you implement this
    println!("── [component] received tokens ──");
    print_tokens(&item, 1);
    let out = replace_plus_with_star(item);
    println!("── [component] transformed tokens ──");
    print_tokens(&out, 1);
    out
}

// ── view! ──────────────────────────────────────────────────────────────────────
//
// Goal: transform this —
//   view! { <Greeting name="World" style={Some("color:red".to_string())} /> }
//
// into this —
//   Greeting(GreetingProps {
//       name: "World".to_string(),
//       style: Some("color:red".to_string()),
//       ..Default::default()
//   })
//
// The grammar you need to parse:
//   < Ident (Ident = Value)* />
//   where Value is either a string literal or a braced expression
//
// Step 1 — define a struct that holds the parsed JSX:
//   struct JsxElement {
//       name: Ident,
//       props: Vec<(Ident, Expr)>,
//   }
//
// Step 2 — implement Parse for it (syn::parse::{Parse, ParseStream}):
//   impl Parse for JsxElement {
//       fn parse(input: ParseStream) -> syn::Result<Self> {
//           ...
//       }
//   }
//
//   Inside parse(), tools you'll use:
//     input.parse::<Token![<]>()?      consume a specific token
//     input.parse::<Ident>()?          consume an identifier
//     input.peek(Token![/])            look ahead without consuming — use to know when props end
//     input.peek(LitStr)               check if next token is a string literal
//     braced!(content in input)        consume a { } group; `content` is the inner ParseStream
//     content.parse::<Expr>()?         parse the braced content as any expression
//
//   Two value forms to handle:
//     name="string"  →  parse LitStr, emit it as  "string".to_string()
//     name={expr}    →  consume the braces, parse inner as Expr, emit as-is
//
// Step 3 — generate the call with quote!:
//   Let props_name = "<Name>Props" as an Ident (Ident::new(&format!(...))).
//   Emit:
//     #name(#props_name {
//         #(#keys: #vals,)*    ←  the * repeats the pattern for each element
//         ..Default::default()
//     })
//
// Step 4 — wire it up:
//   let el = parse_macro_input!(_input as JsxElement);
//   // build the quote! block from el.name and el.props
//   // return expanded.into()

#[proc_macro]
pub fn view(_input: TokenStream) -> TokenStream {
    // placeholder — returns empty tokens until you implement this
    println!("── [view!] received tokens ──");
    print_tokens(&_input, 1);
    TokenStream::new()
}
