use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Exact base-62 alphabet used by Rocicorp's `fractional-indexing` JS library so
/// existing PostgreSQL `sort_key` strings ("a0", "a1", "a2", ...) sort identically
/// with zero data migration.
const BASE62_DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const INTEGER_ZERO: &str = "a0";
const SMALLEST_INTEGER: &str = "A00000000000000000000000000";

fn digit_index(b: u8) -> Result<usize, String> {
    BASE62_DIGITS
        .iter()
        .position(|&c| c == b)
        .ok_or_else(|| format!("Invalid base62 digit: {}", b as char))
}

fn integer_length(head: u8) -> Result<usize, String> {
    if head.is_ascii_lowercase() {
        Ok((head - b'a') as usize + 2)
    } else if head.is_ascii_uppercase() {
        Ok((b'Z' - head) as usize + 2)
    } else {
        Err(format!("Invalid order key head: {}", head as char))
    }
}

fn get_integer_part(key: &str) -> Result<&str, String> {
    let head = *key
        .as_bytes()
        .first()
        .ok_or_else(|| "Empty order key".to_string())?;
    let len = integer_length(head)?;
    if len > key.len() {
        return Err(format!("Invalid order key: {key}"));
    }
    Ok(&key[..len])
}

fn validate_order_key(key: &str) -> Result<(), String> {
    if key == SMALLEST_INTEGER {
        return Err(format!("Invalid order key: {key}"));
    }
    let i = get_integer_part(key)?;
    let f = &key[i.len()..];
    if f.ends_with('0') {
        return Err(format!("Invalid order key (trailing zero): {key}"));
    }
    Ok(())
}

fn increment_integer(x: &str) -> Result<Option<String>, String> {
    let bytes = x.as_bytes();
    let head = bytes[0];
    let mut digs: Vec<u8> = bytes[1..].to_vec();
    let mut carry = true;
    for d in digs.iter_mut().rev() {
        if !carry {
            break;
        }
        let idx = digit_index(*d)? + 1;
        if idx == BASE62_DIGITS.len() {
            *d = BASE62_DIGITS[0];
        } else {
            *d = BASE62_DIGITS[idx];
            carry = false;
        }
    }
    if carry {
        if head == b'Z' {
            return Ok(Some(INTEGER_ZERO.to_string()));
        }
        if head == b'z' {
            return Ok(None);
        }
        let next_head = head + 1;
        if next_head > b'a' {
            digs.push(BASE62_DIGITS[0]);
        } else {
            digs.pop();
        }
        let mut out = String::with_capacity(1 + digs.len());
        out.push(next_head as char);
        out.push_str(std::str::from_utf8(&digs).unwrap());
        Ok(Some(out))
    } else {
        let mut out = String::with_capacity(1 + digs.len());
        out.push(head as char);
        out.push_str(std::str::from_utf8(&digs).unwrap());
        Ok(Some(out))
    }
}

fn decrement_integer(x: &str) -> Result<Option<String>, String> {
    let bytes = x.as_bytes();
    let head = bytes[0];
    let mut digs: Vec<u8> = bytes[1..].to_vec();
    let mut borrow = true;
    for d in digs.iter_mut().rev() {
        if !borrow {
            break;
        }
        let idx = digit_index(*d)?;
        if idx == 0 {
            *d = *BASE62_DIGITS.last().unwrap();
        } else {
            *d = BASE62_DIGITS[idx - 1];
            borrow = false;
        }
    }
    if borrow {
        if head == b'a' {
            return Ok(Some(format!("Z{}", *BASE62_DIGITS.last().unwrap() as char)));
        }
        if head == b'A' {
            return Ok(None);
        }
        let prev_head = head - 1;
        if prev_head < b'Z' {
            digs.push(*BASE62_DIGITS.last().unwrap());
        } else {
            digs.pop();
        }
        let mut out = String::with_capacity(1 + digs.len());
        out.push(prev_head as char);
        out.push_str(std::str::from_utf8(&digs).unwrap());
        Ok(Some(out))
    } else {
        let mut out = String::with_capacity(1 + digs.len());
        out.push(head as char);
        out.push_str(std::str::from_utf8(&digs).unwrap());
        Ok(Some(out))
    }
}

fn midpoint(a: &str, b: Option<&str>) -> Result<String, String> {
    if let Some(b_str) = b
        && a >= b_str
    {
        return Err(format!("{a} >= {b_str}"));
    }
    if a.ends_with('0') || b.is_some_and(|s| s.ends_with('0')) {
        return Err("Trailing zero in fractional part".to_string());
    }
    if let Some(b_str) = b {
        let mut n = 0;
        while n < b_str.len() {
            let ca = a.as_bytes().get(n).copied().unwrap_or(b'0');
            if ca != b_str.as_bytes()[n] {
                break;
            }
            n += 1;
        }
        if n > 0 {
            let suffix = midpoint(&a[n.min(a.len())..], Some(&b_str[n..]))?;
            return Ok(format!("{}{}", &b_str[..n], suffix));
        }
    }
    let digit_a = match a.as_bytes().first() {
        Some(&c) => digit_index(c)?,
        None => 0,
    };
    let digit_b = match b.and_then(|s| s.as_bytes().first()) {
        Some(&c) => digit_index(c)?,
        None => BASE62_DIGITS.len(),
    };
    if digit_b - digit_a > 1 {
        let mid = (0.5 * (digit_a + digit_b) as f64).round() as usize;
        Ok((BASE62_DIGITS[mid] as char).to_string())
    } else if let Some(b_str) = b {
        if b_str.len() > 1 {
            Ok(b_str[..1].to_string())
        } else {
            let rest = if a.len() > 1 { &a[1..] } else { "" };
            let tail = midpoint(rest, None)?;
            Ok(format!("{}{}", BASE62_DIGITS[digit_a] as char, tail))
        }
    } else {
        let rest = if a.len() > 1 { &a[1..] } else { "" };
        let tail = midpoint(rest, None)?;
        Ok(format!("{}{}", BASE62_DIGITS[digit_a] as char, tail))
    }
}

/// Rocicorp `fractional-indexing` compatible key generator.
pub fn generate_key_between(a: Option<&str>, b: Option<&str>) -> Result<String, String> {
    if let Some(a_str) = a {
        validate_order_key(a_str)?;
    }
    if let Some(b_str) = b {
        validate_order_key(b_str)?;
    }
    if let (Some(a_str), Some(b_str)) = (a, b)
        && a_str >= b_str
    {
        return Err(format!("{a_str} >= {b_str}"));
    }
    match (a, b) {
        (None, None) => Ok(INTEGER_ZERO.to_string()),
        (None, Some(b_str)) => {
            let ib = get_integer_part(b_str)?;
            let fb = &b_str[ib.len()..];
            if ib == SMALLEST_INTEGER {
                return Ok(format!("{ib}{}", midpoint("", Some(fb))?));
            }
            if ib < b_str {
                return Ok(ib.to_string());
            }
            let res = decrement_integer(ib)?
                .ok_or_else(|| "Cannot decrement smallest integer".to_string())?;
            Ok(res)
        }
        (Some(a_str), None) => {
            let ia = get_integer_part(a_str)?;
            let fa = &a_str[ia.len()..];
            if let Some(i) = increment_integer(ia)? {
                Ok(i)
            } else {
                Ok(format!("{ia}{}", midpoint(fa, None)?))
            }
        }
        (Some(a_str), Some(b_str)) => {
            let ia = get_integer_part(a_str)?;
            let fa = &a_str[ia.len()..];
            let ib = get_integer_part(b_str)?;
            let fb = &b_str[ib.len()..];
            if ia == ib {
                return Ok(format!("{ia}{}", midpoint(fa, Some(fb))?));
            }
            let i = increment_integer(ia)?
                .ok_or_else(|| "Cannot increment largest integer".to_string())?;
            if i.as_str() < b_str {
                Ok(i)
            } else {
                Ok(format!("{ia}{}", midpoint(fa, None)?))
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SortableSibling {
    pub id: Uuid,
    pub sort_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReorderOutcome {
    Unchanged,
    Moved(String),
}

pub fn reorder_by_sort_key(
    siblings: &[SortableSibling],
    row_id: Uuid,
    target_number: usize,
) -> Result<ReorderOutcome, String> {
    let current_index = siblings
        .iter()
        .position(|s| s.id == row_id)
        .ok_or_else(|| format!("Row {row_id} not found."))?;
    if target_number < 1 || target_number > siblings.len() {
        return Err(format!(
            "Target number {target_number} is out of bounds (1–{}).",
            siblings.len()
        ));
    }
    let target_index = target_number - 1;
    if target_index == current_index {
        return Ok(ReorderOutcome::Unchanged);
    }

    let rest: Vec<&SortableSibling> = siblings.iter().filter(|s| s.id != row_id).collect();
    let before = if target_index > 0 {
        rest[target_index - 1].sort_key.as_deref()
    } else {
        None
    };
    let after = if target_index < rest.len() {
        rest[target_index].sort_key.as_deref()
    } else {
        None
    };
    let new_key = generate_key_between(before, after)?;
    Ok(ReorderOutcome::Moved(new_key))
}
