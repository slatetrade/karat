//! Width aliases for [`Atomic`] over the integer aliases of 1 to 63 bits (omitting the native
//! widths 8, 16, 32 and 64).

use crate::Atomic;

macro_rules! atomic_aliases {
  ($([$($gate:tt)*] $cell:literal: $($name:ident = $alias:ident),+;)+) => {$(
    atomic_aliases!(@row ($($gate)*) $cell $($name = $alias),+);
  )+};
  (@row $gate:tt $cell:literal $($name:ident = $alias:ident),+) => {$(
    #[cfg $gate]
    #[cfg_attr(docsrs, doc(cfg $gate))]
    #[doc = concat!(
      "An atomic [`", stringify!($alias), "`](super::", stringify!($alias), "), in ", $cell, "."
    )]
    pub type $name = Atomic<super::$alias>;
  )+};
}

atomic_aliases! {
  [target_has_atomic = "8"] "core's `AtomicU8`":
    AtomicU1 = u1, AtomicU2 = u2, AtomicU3 = u3, AtomicU4 = u4, AtomicU5 = u5, AtomicU6 = u6,
    AtomicU7 = u7;
  [target_has_atomic = "8"] "core's `AtomicI8`":
    AtomicI1 = i1, AtomicI2 = i2, AtomicI3 = i3, AtomicI4 = i4, AtomicI5 = i5, AtomicI6 = i6,
    AtomicI7 = i7;
  [target_has_atomic = "16"] "core's `AtomicU16`":
    AtomicU9 = u9, AtomicU10 = u10, AtomicU11 = u11, AtomicU12 = u12, AtomicU13 = u13,
    AtomicU14 = u14, AtomicU15 = u15;
  [target_has_atomic = "16"] "core's `AtomicI16`":
    AtomicI9 = i9, AtomicI10 = i10, AtomicI11 = i11, AtomicI12 = i12, AtomicI13 = i13,
    AtomicI14 = i14, AtomicI15 = i15;
  [target_has_atomic = "32"] "core's `AtomicU32`":
    AtomicU17 = u17, AtomicU18 = u18, AtomicU19 = u19, AtomicU20 = u20, AtomicU21 = u21,
    AtomicU22 = u22, AtomicU23 = u23, AtomicU24 = u24, AtomicU25 = u25, AtomicU26 = u26,
    AtomicU27 = u27, AtomicU28 = u28, AtomicU29 = u29, AtomicU30 = u30, AtomicU31 = u31;
  [target_has_atomic = "32"] "core's `AtomicI32`":
    AtomicI17 = i17, AtomicI18 = i18, AtomicI19 = i19, AtomicI20 = i20, AtomicI21 = i21,
    AtomicI22 = i22, AtomicI23 = i23, AtomicI24 = i24, AtomicI25 = i25, AtomicI26 = i26,
    AtomicI27 = i27, AtomicI28 = i28, AtomicI29 = i29, AtomicI30 = i30, AtomicI31 = i31;
  [target_has_atomic = "64"] "core's `AtomicU64`":
    AtomicU33 = u33, AtomicU34 = u34, AtomicU35 = u35, AtomicU36 = u36, AtomicU37 = u37,
    AtomicU38 = u38, AtomicU39 = u39, AtomicU40 = u40, AtomicU41 = u41, AtomicU42 = u42,
    AtomicU43 = u43, AtomicU44 = u44, AtomicU45 = u45, AtomicU46 = u46, AtomicU47 = u47,
    AtomicU48 = u48, AtomicU49 = u49, AtomicU50 = u50, AtomicU51 = u51, AtomicU52 = u52,
    AtomicU53 = u53, AtomicU54 = u54, AtomicU55 = u55, AtomicU56 = u56, AtomicU57 = u57,
    AtomicU58 = u58, AtomicU59 = u59, AtomicU60 = u60, AtomicU61 = u61, AtomicU62 = u62,
    AtomicU63 = u63;
  [target_has_atomic = "64"] "core's `AtomicI64`":
    AtomicI33 = i33, AtomicI34 = i34, AtomicI35 = i35, AtomicI36 = i36, AtomicI37 = i37,
    AtomicI38 = i38, AtomicI39 = i39, AtomicI40 = i40, AtomicI41 = i41, AtomicI42 = i42,
    AtomicI43 = i43, AtomicI44 = i44, AtomicI45 = i45, AtomicI46 = i46, AtomicI47 = i47,
    AtomicI48 = i48, AtomicI49 = i49, AtomicI50 = i50, AtomicI51 = i51, AtomicI52 = i52,
    AtomicI53 = i53, AtomicI54 = i54, AtomicI55 = i55, AtomicI56 = i56, AtomicI57 = i57,
    AtomicI58 = i58, AtomicI59 = i59, AtomicI60 = i60, AtomicI61 = i61, AtomicI62 = i62,
    AtomicI63 = i63;
}
