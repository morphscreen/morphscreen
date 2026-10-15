//! TeX as plain Unicode for the Math component: Greek letters, operators,
//! fractions, roots, super- and subscripts. Every renderer shows the result
//! as text, so formulas read the same on the web, iOS and Android.

use alloc::string::String;
use alloc::vec::Vec;

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"), ("zeta", "ζ"), ("eta", "η"),
    ("theta", "θ"), ("vartheta", "ϑ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("pi", "π"),
    ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"),
    ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"),
    ("times", "×"), ("cdot", "·"), ("div", "÷"), ("pm", "±"), ("mp", "∓"), ("le", "≤"), ("leq", "≤"), ("ge", "≥"), ("geq", "≥"), ("ne", "≠"),
    ("neq", "≠"), ("approx", "≈"), ("equiv", "≡"), ("sim", "∼"), ("propto", "∝"), ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"),
    ("sum", "∑"), ("prod", "∏"), ("int", "∫"), ("iint", "∬"), ("oint", "∮"), ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"),
    ("Rightarrow", "⇒"), ("Leftarrow", "⇐"), ("Leftrightarrow", "⇔"), ("leftrightarrow", "↔"), ("mapsto", "↦"), ("in", "∈"), ("notin", "∉"),
    ("subset", "⊂"), ("subseteq", "⊆"), ("supset", "⊃"), ("cup", "∪"), ("cap", "∩"), ("forall", "∀"), ("exists", "∃"), ("emptyset", "∅"),
    ("varnothing", "∅"), ("circ", "∘"), ("degree", "°"), ("ldots", "…"), ("cdots", "⋯"), ("dots", "…"), ("hbar", "ℏ"), ("ell", "ℓ"),
    ("angle", "∠"), ("perp", "⊥"), ("parallel", "∥"), ("neg", "¬"), ("land", "∧"), ("lor", "∨"), ("oplus", "⊕"), ("otimes", "⊗"),
    ("langle", "⟨"), ("rangle", "⟩"), ("lfloor", "⌊"), ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"), ("prime", "′"), ("log", "log"),
    ("ln", "ln"), ("sin", "sin"), ("cos", "cos"), ("tan", "tan"), ("exp", "exp"), ("lim", "lim"), ("max", "max"), ("min", "min"), ("det", "det"),
    ("quad", "  "), ("qquad", "    "), ("{", "{"), ("}", "}"), ("%", "%"), ("$", "$"), ("&", "&"), ("_", "_"), ("#", "#"), ("|", "‖"),
];

const BLACKBOARD: &[(char, char)] = &[('R', 'ℝ'), ('N', 'ℕ'), ('Z', 'ℤ'), ('Q', 'ℚ'), ('C', 'ℂ'), ('P', 'ℙ')];

fn script(c: char, sup: bool) -> Option<char> {
    const SUP: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ";
    const SUB: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₙᵢ";
    const FROM: &str = "0123456789+-=()ni";
    let k = FROM.chars().position(|x| x == c);
    if let Some(k) = k {
        return (if sup { SUP } else { SUB }).chars().nth(k);
    }
    if sup {
        // Superscript letters Unicode has (no q, C, F, Q, S, X, Y, Z).
        return "abcdefghijklmoprstuvwxyzABDEGHIJKLMNOPRTUVW"
            .chars()
            .zip("ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐᵒᵖʳˢᵗᵘᵛʷˣʸᶻᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂ".chars())
            .find(|(f, _)| *f == c)
            .map(|(_, t)| t);
    }
    // Subscript letters Unicode has.
    "aeohklmpstjrux".chars().zip("ₐₑₒₕₖₗₘₚₛₜⱼᵣᵤₓ".chars()).find(|(f, _)| *f == c).map(|(_, t)| t)
}

struct P<'a> {
    s: &'a [char],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    /// One argument: a {group}, a \command, or a single character.
    fn arg(&mut self) -> String {
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        match self.peek() {
            Some('{') => {
                self.i += 1;
                self.until('}')
            }
            Some('\\') => {
                let mut o = String::new();
                self.command(&mut o);
                o
            }
            Some(c) => {
                self.i += 1;
                String::from(c)
            }
            None => String::new(),
        }
    }

    /// Converts up to the closing `end` (consumed) or the end of input.
    fn until(&mut self, end: char) -> String {
        let mut o = String::new();
        while let Some(c) = self.peek() {
            if c == end {
                self.i += 1;
                break;
            }
            self.one(&mut o);
        }
        o
    }

    fn command(&mut self, o: &mut String) {
        self.i += 1;
        let start = self.i;
        while self.peek().map_or(false, |c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        if self.i == start {
            // \, \; \! \{ and friends: one symbol character.
            if let Some(c) = self.peek() {
                self.i += 1;
                match c {
                    ',' | ';' | ':' | ' ' => o.push(' '),
                    '!' => {}
                    _ => o.push_str(SYMBOLS.iter().find(|(k, _)| k.len() == 1 && k.starts_with(c)).map_or("", |(_, v)| v)),
                }
            }
            return;
        }
        let name: String = self.s[start..self.i].iter().collect();
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let (a, b) = (self.arg(), self.arg());
                o.push_str(&group(&a));
                o.push('/');
                o.push_str(&group(&b));
            }
            "sqrt" => {
                let mut index = String::new();
                if self.peek() == Some('[') {
                    self.i += 1;
                    index = self.until(']');
                }
                let a = self.arg();
                for c in index.chars() {
                    o.push(script(c, true).unwrap_or(c));
                }
                o.push('√');
                o.push_str(&group(&a));
            }
            "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" | "textbf" | "mathsf" | "mathtt" | "boldsymbol" => {
                let a = self.arg();
                o.push_str(&a);
            }
            "mathbb" => {
                let a = self.arg();
                for c in a.chars() {
                    o.push(BLACKBOARD.iter().find(|(f, _)| *f == c).map_or(c, |(_, t)| *t));
                }
            }
            "bar" | "overline" | "hat" | "vec" | "dot" | "tilde" => {
                let mark = match name.as_str() {
                    "bar" | "overline" => '\u{0304}',
                    "hat" => '\u{0302}',
                    "vec" => '\u{20D7}',
                    "dot" => '\u{0307}',
                    _ => '\u{0303}',
                };
                for c in self.arg().chars() {
                    o.push(c);
                    o.push(mark);
                }
            }
            "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "displaystyle" | "limits" => {}
            _ => match SYMBOLS.iter().find(|(k, _)| *k == name) {
                Some((_, v)) => o.push_str(v),
                None => o.push_str(&name),
            },
        }
    }

    fn one(&mut self, o: &mut String) {
        let c = self.peek().unwrap();
        match c {
            '\\' => self.command(o),
            '^' | '_' => {
                self.i += 1;
                let a = self.arg();
                let mapped: Option<String> = a.chars().map(|x| script(x, c == '^')).collect();
                match mapped {
                    Some(m) => o.push_str(&m),
                    None => {
                        o.push(c);
                        o.push_str(&group(&a));
                    }
                }
            }
            '{' => {
                self.i += 1;
                let inner = self.until('}');
                o.push_str(&inner);
            }
            '}' => self.i += 1,
            '~' => {
                self.i += 1;
                o.push(' ');
            }
            _ => {
                self.i += 1;
                o.push(c);
            }
        }
    }
}

/// Parentheses around anything longer than one term.
fn group(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() <= 1 || t.chars().all(|c| c.is_alphanumeric() || c == '.') {
        String::from(t)
    } else {
        let mut o = String::from("(");
        o.push_str(t);
        o.push(')');
        o
    }
}

/// `\frac{1}{2} m v^2` as "1/2 m v²".
pub fn to_unicode(tex: &str) -> String {
    let chars: Vec<char> = tex.trim().trim_matches('$').chars().collect();
    let mut p = P { s: &chars, i: 0 };
    let mut o = String::new();
    while p.peek().is_some() {
        p.one(&mut o);
    }
    // Collapse runs of spaces.
    let mut out = String::with_capacity(o.len());
    let mut space = false;
    for c in o.trim().chars() {
        if c == ' ' {
            if !space {
                out.push(c);
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}
