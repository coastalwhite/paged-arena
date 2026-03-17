use arena::Arena;

#[derive(Debug, Clone, Copy)]
pub struct T(u64);
#[derive(Debug, Clone, Copy)]
pub struct U(u64, u64);

fn main() {
    let mut arena = Arena::new();

    let t = arena.add(T(42));
    let u = arena.add(U(13, 37));

    dbg!(t);
    dbg!(u);

    let r = arena.extend(std::iter::repeat_n(5101996u64, 4096 * 100).collect());

    assert!(r.iter().all(|v| *v == 5101996u64));
    
    arena.reset();

    let u = arena.add(U(13, 37));
    dbg!(u);
}
