//! Lua tables: an array part for 1..n and a hash part that keeps insertion order for `next`.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::rc::Rc;

use crate::value::{Str, TableRef, Value};

/// Hashes a key eight bytes at a time: scripts look up a name for nearly everything they do.
#[derive(Default)]
pub struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        // The product's high bits are the well mixed ones, and tables use the low ones too.
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.write_u64(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut last = [0; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.write_u64(u64::from_le_bytes(last));
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(value.into());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

#[derive(PartialEq, Eq, Hash, Clone)]
enum Key {
    Bool(bool),
    Num(u32),
    Str(Str),
    Ptr(usize),
}

fn key_of(v: &Value) -> Option<Key> {
    Some(match v {
        Value::Nil => return None,
        Value::Bool(b) => Key::Bool(*b),
        Value::Num(n) if n.is_nan() => return None,
        Value::Num(n) => Key::Num(if *n == 0.0 { 0 } else { n.to_bits() }),
        Value::Str(s) => Key::Str(s.clone()),
        Value::Table(t) => Key::Ptr(Rc::as_ptr(t) as *const u8 as usize),
        Value::Func(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
        Value::Native(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
        Value::Thread(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
        Value::Userdata(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
    })
}

/// `next` was given a key the table does not have.
#[derive(Debug, Clone, Copy)]
pub struct InvalidKey;

#[derive(Default)]
pub struct Table {
    arr: Vec<Value>,
    map: HashMap<Key, usize, BuildHasherDefault<KeyHasher>>,
    ents: Vec<(Value, Value)>,
    live: usize,
    pub meta: Option<TableRef>,
}

impl Table {
    pub fn new() -> Table {
        Table::default()
    }

    pub fn with_capacity(narr: usize, nhash: usize) -> Table {
        Table {
            arr: Vec::with_capacity(narr),
            map: HashMap::with_capacity_and_hasher(nhash, Default::default()),
            ents: Vec::with_capacity(nhash),
            ..Default::default()
        }
    }

    fn arr_index(&self, v: &Value) -> Option<usize> {
        if let Value::Num(n) = v {
            let i = *n as usize;
            if i as f32 == *n && i >= 1 && i <= self.arr.len() {
                return Some(i - 1);
            }
        }
        None
    }

    pub fn get(&self, k: &Value) -> Value {
        if let Some(i) = self.arr_index(k) {
            return self.arr[i].clone();
        }
        match key_of(k).and_then(|k| self.map.get(&k)) {
            Some(&i) => self.ents[i].1.clone(),
            None => Value::Nil,
        }
    }

    pub fn get_str(&self, s: &str) -> Value {
        match self.map.get(&Key::Str(Rc::from(s.as_bytes()))) {
            Some(&i) => self.ents[i].1.clone(),
            None => Value::Nil,
        }
    }

    pub fn get_int(&self, i: usize) -> Value {
        if i >= 1 && i <= self.arr.len() {
            return self.arr[i - 1].clone();
        }
        self.get(&Value::Num(i as f32))
    }

    pub fn set_str(&mut self, s: &str, v: Value) {
        let _ = self.set(Value::str(s), v);
    }

    pub fn set_int(&mut self, i: usize, v: Value) {
        let _ = self.set(Value::Num(i as f32), v);
    }

    pub fn set(&mut self, k: Value, v: Value) -> Result<(), &'static str> {
        if let Value::Nil = k {
            return Err("table index is nil");
        }
        if let Value::Num(n) = k {
            if n.is_nan() {
                return Err("table index is NaN");
            }
            let i = n as usize;
            if i as f32 == n && i >= 1 {
                if i <= self.arr.len() {
                    self.arr[i - 1] = v;
                    while matches!(self.arr.last(), Some(Value::Nil)) {
                        self.arr.pop();
                    }
                    return Ok(());
                }
                if i == self.arr.len() + 1 {
                    if v.is_nil() {
                        self.hash_set(k, v);
                        return Ok(());
                    }
                    // a stale hash entry for this index must not shadow the array
                    self.hash_set(k, Value::Nil);
                    self.arr.push(v);
                    self.migrate();
                    return Ok(());
                }
            }
        }
        self.hash_set(k, v);
        Ok(())
    }

    fn migrate(&mut self) {
        while !self.map.is_empty() {
            let key = Key::Num(((self.arr.len() + 1) as f32).to_bits());
            match self.map.get(&key) {
                Some(&i) if !self.ents[i].1.is_nil() => {
                    let v = std::mem::take(&mut self.ents[i].1);
                    self.live -= 1;
                    self.arr.push(v);
                }
                _ => break,
            }
        }
    }

    fn hash_set(&mut self, k: Value, v: Value) {
        let Some(key) = key_of(&k) else { return };
        if let Some(&i) = self.map.get(&key) {
            let was = !self.ents[i].1.is_nil();
            let is = !v.is_nil();
            self.ents[i].1 = v;
            match (was, is) {
                (false, true) => self.live += 1,
                (true, false) => self.live -= 1,
                _ => {}
            }
            return;
        }
        if v.is_nil() {
            return;
        }
        if self.ents.len() > 2 * self.live + 8 {
            self.compact();
        }
        self.map.insert(key, self.ents.len());
        self.ents.push((k, v));
        self.live += 1;
    }

    fn compact(&mut self) {
        self.ents.retain(|(_, v)| !v.is_nil());
        self.map.clear();
        for (i, (k, _)) in self.ents.iter().enumerate() {
            if let Some(key) = key_of(k) {
                self.map.insert(key, i);
            }
        }
    }

    /// The border `#t` (5.0's `table.getn`).
    pub fn len(&self) -> usize {
        self.arr.len()
    }

    pub fn is_empty(&self) -> bool {
        self.arr.is_empty() && self.live == 0
    }

    /// Next pair after `k` (nil starts). Err if `k` is not a key of the table.
    pub fn next(&self, k: &Value) -> Result<Option<(Value, Value)>, InvalidKey> {
        let mut ai = 0;
        let mut hi = 0;
        if !k.is_nil() {
            if let Some(i) = self.arr_index(k) {
                ai = i + 1;
            } else {
                ai = self.arr.len();
                match key_of(k).and_then(|k| self.map.get(&k)) {
                    Some(&i) => hi = i + 1,
                    None => return Err(InvalidKey),
                }
            }
        }
        while ai < self.arr.len() {
            if !self.arr[ai].is_nil() {
                return Ok(Some((Value::Num((ai + 1) as f32), self.arr[ai].clone())));
            }
            ai += 1;
        }
        while hi < self.ents.len() {
            if !self.ents[hi].1.is_nil() {
                return Ok(Some(self.ents[hi].clone()));
            }
            hi += 1;
        }
        Ok(None)
    }

    pub fn array_part(&self) -> &[Value] {
        &self.arr
    }

    pub fn insert_at(&mut self, pos: usize, v: Value) {
        let n = self.len();
        for i in (pos..=n).rev() {
            let x = self.get_int(i);
            self.set_int(i + 1, x);
        }
        self.set_int(pos, v);
    }
}

#[allow(dead_code)]
fn _assert_hash(_: &impl Hash) {}
