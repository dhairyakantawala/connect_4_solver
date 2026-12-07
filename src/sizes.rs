/// Calls `$f::<W, H>(args)` for a runtime board size. Every listed size is provable live.
#[macro_export]
macro_rules! with_size {
    ($w:expr, $h:expr, $f:ident ( $($a:expr),* )) => {
        $crate::with_size!(@ $w, $h, $f, ($($a),*), 4 4, 4 5, 4 6, 4 7, 4 8, 5 4, 5 5, 5 6, 5 7, 5 8, 6 4, 6 5, 6 6, 7 4, 7 5, 7 6, 8 4)
    };
    (@ $w:expr, $h:expr, $f:ident, $args:tt, $($x:literal $y:literal),*) => {
        match ($w, $h) { $(($x, $y) => Some($crate::with_size!(! $f, $x, $y, $args)),)* _ => None }
    };
    (! $f:ident, $x:literal, $y:literal, ($($a:expr),*)) => { $f::<$x, $y>($($a),*) };
}
