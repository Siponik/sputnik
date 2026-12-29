// Positional parts in display order: decoration, eye, mouth, eye, decoration.
// An empty model tells Slint to keep the original text or emoji intact.
pub fn parts(input: &str) -> Vec<String> {
    let chars: Vec<_> = input.chars().collect();
    if !(2..=5).contains(&chars.len())
        || chars.iter().any(|c| c.is_whitespace() || c.is_control() || matches!(*c, '\u{200d}' | '\u{fe0f}' | '\u{fe0e}'))
    {
        return vec![];
    }
    let mut body = chars.as_slice();
    let (mut left, mut right) = (String::new(), String::new());
    if let [a, _, _, _, b] = body {
        if matches!((*a,*b), ('(',')') | ('[',']') | ('{','}') | ('<','>') | ('=','=') | ('*','*') | ('~','~') | ('♥','♥') | ('!','!')) {
            left = a.to_string();
            right = b.to_string();
            body = &body[1..4];
        }
    }
    if body.len() >= 4 && matches!(body[0], '!' | '?' | '~' | '♥' | '*' | '=') {
        left = body[0].to_string();
        body = &body[1..];
    }
    if body.len() >= 4 && matches!(body[body.len() - 1], '!' | '?' | '~' | '♥' | '*' | '=' | ';') {
        right = body[body.len() - 1].to_string();
        body = &body[..body.len() - 1];
    }
    let eyes = |c: char| "^Oo0-<>*TxX@$.+;uU|=♥•ТхХОо".contains(c);
    // Sideways shorthand has an eye token, optional nose and a mouth.
    if let [eye, mouth] | [eye, '-', mouth] = body {
        if matches!(eye, ':' | ';' | '=' | '8' | 'B' | 'X' | 'x')
            && matches!(mouth, ')' | '(' | 'D' | '3' | 'P' | 'p' | 'o' | 'O' | '/' | '|')
        {
            let (a, b) = match eye {
                ';' => ("|","^"), '8' | 'B' => ("B","B"), 'X' | 'x' => ("x","x"),
                '=' => ("=","="), _ => ("|","|"),
            };
            return vec![left, a.into(), mouth.to_string(), b.into(), right];
        }
    }
    let (a, b) = (body[0], body[body.len() - 1]);
    let inner = &body[1..body.len() - 1];
    if inner.is_empty() && (a != '^' || b != '^') { return vec![]; }
    // Preserve names/initials. An underscore explicitly separates custom eyes.
    if (!eyes(a) || !eyes(b)) && inner != ['_'] { return vec![]; }
    if body.iter().all(|c| c.is_alphanumeric()) &&
        !(inner == ['w'] && matches!(a,'u'|'U'|'o'|'O') && matches!(b,'u'|'U'|'o'|'O')) {
        return vec![];
    }
    let mouth = if inner.is_empty() { "‿".into() } else { inner.iter().collect() };
    vec![left, a.to_string(), mouth, b.to_string(), right]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combinations() {
        assert_eq!(parts("(^_^)"), ["(","^","_","^",")"]);
        assert_eq!(parts("=Oω^="), ["=","O","ω","^","="]);
        assert_eq!(parts("^_O;"), ["","^","_","O",";"]);
        assert_eq!(parts("*w*"), ["","*","w","*",""]);
        assert_eq!(parts("O___x"), ["","O","___","x",""]);
        assert_eq!(parts("Q_Ж"), ["","Q","_","Ж",""]);
        assert_eq!(parts(";-)"), ["","|",")","^",""]);
        for v in ["МК","ABC","👩‍💻","✨","too","", "000","Иван"] {
            assert!(parts(v).is_empty(), "{v}");
        }
    }
}

// Store only what the user can type. Tiles and manual entry share parts().
const BATCH: usize = 10;
const PRESETS: [&str; 100] = [
    "^_^", ";)", "=^w^=", "O_o", "B)", ":D", "-_-", "*_*", "T_T", "x_x",
    "^w^", "^v^", "^o^", "^~^", "^.^", "^-^", "^D^", "^P^", "^_O", "^_O;",
    "O_O", "0_0", "o_o", "o_O", "O.O", "O~O", "O-O", "O_O!", "O_o?", "O__O",
    ">_<", ">.<", ">w<", ">o<", ">~<", ">D<", ">-<", ">P<", ">_<;", "(>_<)",
    "*w*", "*.*", "*o*", "*D*", "*~*", "*v*", "*P*", "[*_*]", "*^_^*", "*OwO*",
    "@_@", "@.@", "@~@", "$_$", "$w$", "+_+", "+.+", "+w+", "=_=", "=w=",
    "UwU", "OwO", "U_U", "U.U", "U~U", "-w-", "-.-", "-_O", "O_-", "-_-;",
    "T.T", "T~T", "T_T;", ";_;", "x.x", "x~x", "x_x!", "X_X;", "XD", "XP",
    ":)", ":(", ":3", ":P", ":o", ":O", ";P", ";D", "B(", "BD",
    "(^_^)", "[O_O]", "(-_-)", "[>_<]", "(T_T)", "=OwO=", "=^.^=", "=o_o=", "!^_^?", "~^w^~",
];

pub struct Deck {
    order: Vec<&'static str>,
    offset: usize,
}

impl Deck {
    pub fn new(shuffle: impl FnOnce(&mut [&'static str])) -> Self {
        let mut order = PRESETS.to_vec();
        shuffle(&mut order[BATCH..]);
        Self { order, offset: 0 }
    }

    pub fn current(&self) -> Vec<String> {
        self.order[self.offset..self.offset + BATCH].iter().map(|s| s.to_string()).collect()
    }

    pub fn advance(&mut self, shuffle: impl FnOnce(&mut [&'static str])) {
        self.offset += BATCH;
        if self.offset == self.order.len() {
            let previous = self.order[self.offset - BATCH..].to_vec();
            shuffle(&mut self.order);
            // Even across cycles, all ten tiles should change.
            self.order.sort_by_key(|s| previous.contains(s));
            self.offset = 0;
        }
    }
}

#[cfg(test)]
mod deck_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn printable_distinct_parts() {
        let mut seen = HashSet::new();
        for code in PRESETS {
            assert!(code.is_ascii() && code.len() <= 5, "{code}");
            let face = parts(code);
            assert_eq!(face.len(), 5, "{code}");
            assert!(seen.insert(face), "{code}");
        }
    }

    #[test]
    fn complete_cycles_without_adjacent_repeats() {
        let mut deck = Deck::new(|rest| rest.reverse());
        let mut previous = HashSet::new();
        for _ in 0..3 {
            let mut seen = HashSet::new();
            for _ in 0..PRESETS.len() / BATCH {
                let batch: HashSet<_> = deck.current().into_iter().collect();
                assert_eq!(batch.len(), BATCH);
                assert!(previous.is_disjoint(&batch));
                seen.extend(batch.iter().cloned());
                previous = batch;
                deck.advance(|all| all.reverse());
            }
            assert_eq!(seen.len(), PRESETS.len());
        }
    }
}
