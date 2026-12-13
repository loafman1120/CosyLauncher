use std::cmp::Ordering;

// Each nested list in HMCL's VersionNumber is the last item of its parent.
// Store the depth instead of recursing on arbitrary manifest input.
struct Part<'a> {
    depth: usize,
    value: &'a str,
    number: bool,
}
impl Part<'_> {
    fn missing(&self) -> Ordering {
        if self.number {
            return self.value.len().cmp(&0);
        }
        let s = self.value.trim().to_ascii_lowercase();
        if ["alpha", "beta", "pre", "rc", "experimental"]
            .iter()
            .any(|prefix| s.starts_with(prefix))
        {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }
    fn compare(&self, other: &Self) -> Ordering {
        match self.depth.cmp(&other.depth) {
            Ordering::Less => return self.number.cmp(&false).then(Ordering::Less),
            Ordering::Greater => return other.compare(self).reverse(),
            Ordering::Equal => {}
        }
        self.number.cmp(&other.number).then_with(|| {
            if self.number {
                self.value
                    .len()
                    .cmp(&other.value.len())
                    .then_with(|| self.value.cmp(other.value))
            } else {
                self.value.cmp(other.value)
            }
        })
    }
}

fn parts(s: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut digit = false;
    for (i, c) in s.char_indices().chain(std::iter::once((s.len(), '-'))) {
        let separator = c.is_ascii_punctuation();
        if separator || (i > start && digit != c.is_ascii_digit()) {
            let raw = &s[start..i];
            let number = raw.is_empty() || digit;
            let value = if number {
                raw.trim_start_matches('0')
            } else {
                raw
            };
            out.push(Part {
                depth,
                value,
                number,
            });
            if c != '.' {
                while out
                    .last()
                    .is_some_and(|t| t.depth == depth && t.value.is_empty())
                {
                    out.pop();
                }
                depth += 1;
            }
            start = i + usize::from(separator);
        }
        digit = c.is_ascii_digit();
    }
    out
}
/// Compare dotted numeric versions, nested qualifiers and pre-release suffixes.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let mut a = parts(a).into_iter();
    let mut b = parts(b).into_iter();
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) => {
                let order = x.compare(&y);
                if !order.is_eq() {
                    return order;
                }
            }
            (Some(x), None) => return x.missing(),
            (None, Some(y)) => return y.missing().reverse(),
            (None, None) => return Ordering::Equal,
        }
    }
}
