//! Width and format aliases for [`Atomic`] over the integer aliases of 1 to 63 bits and, with the
//! `portable-atomic` feature, of 65 to 127 bits (omitting the native widths 8, 16, 32 and 64),
//! over the binary floating-point formats and over `f32` and `f64`, in core's cells and, where
//! core has none on the target, in `portable-atomic`'s.

use crate::{Atomic, atomic::portable_rows};

macro_rules! atomic_aliases {
  ($gate:tt $owner:literal $cell:ident: $($name:ident = $alias:ident),+) => {$(
    #[cfg $gate]
    #[cfg_attr(docsrs, doc(cfg $gate))]
    #[doc = concat!(
      "An atomic [`", stringify!($alias), "`](super::", stringify!($alias), "), in ", $owner, "'s `",
      stringify!($cell), "`."
    )]
    pub type $name = Atomic<super::$alias>;
  )+};
}

/// Writes the aliases of the widths that a cell holds. A row is the cell's native integer, the gate,
/// and the crate and the name of the cell.
macro_rules! cell_aliases {
  (@portable $uint:ident $ucell:ident, $int:ident $icell:ident) => {
    cell_aliases!($uint (feature = "portable-atomic") "`portable-atomic`" $ucell);
    cell_aliases!($int (feature = "portable-atomic") "`portable-atomic`" $icell);
  };
  (u8 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicU1 = u1, AtomicU2 = u2, AtomicU3 = u3, AtomicU4 = u4, AtomicU5 = u5, AtomicU6 = u6,
        AtomicU7 = u7,
        AtomicF8E4M3 = f8e4m3, AtomicF8E5M2 = f8e5m2, AtomicF6E2M3 = f6e2m3, AtomicF6E3M2 = f6e3m2,
        AtomicF4E2M1 = f4e2m1
    }
  };
  (i8 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicI1 = i1, AtomicI2 = i2, AtomicI3 = i3, AtomicI4 = i4, AtomicI5 = i5, AtomicI6 = i6,
        AtomicI7 = i7
    }
  };
  (u16 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicU9 = u9, AtomicU10 = u10, AtomicU11 = u11, AtomicU12 = u12, AtomicU13 = u13,
        AtomicU14 = u14, AtomicU15 = u15,
        AtomicF16 = f16, AtomicBf16 = bf16
    }
  };
  (i16 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicI9 = i9, AtomicI10 = i10, AtomicI11 = i11, AtomicI12 = i12, AtomicI13 = i13,
        AtomicI14 = i14, AtomicI15 = i15
    }
  };
  (u32 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicU17 = u17, AtomicU18 = u18, AtomicU19 = u19, AtomicU20 = u20, AtomicU21 = u21,
        AtomicU22 = u22, AtomicU23 = u23, AtomicU24 = u24, AtomicU25 = u25, AtomicU26 = u26,
        AtomicU27 = u27, AtomicU28 = u28, AtomicU29 = u29, AtomicU30 = u30, AtomicU31 = u31
    }

    #[cfg $gate]
    #[cfg_attr(docsrs, doc(cfg $gate))]
    #[doc = concat!("An atomic `f32`, in ", $owner, "'s `", stringify!($cell), "`.")]
    pub type AtomicF32 = Atomic<f32>;
  };
  (i32 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicI17 = i17, AtomicI18 = i18, AtomicI19 = i19, AtomicI20 = i20, AtomicI21 = i21,
        AtomicI22 = i22, AtomicI23 = i23, AtomicI24 = i24, AtomicI25 = i25, AtomicI26 = i26,
        AtomicI27 = i27, AtomicI28 = i28, AtomicI29 = i29, AtomicI30 = i30, AtomicI31 = i31
    }
  };
  (u64 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicU33 = u33, AtomicU34 = u34, AtomicU35 = u35, AtomicU36 = u36, AtomicU37 = u37,
        AtomicU38 = u38, AtomicU39 = u39, AtomicU40 = u40, AtomicU41 = u41, AtomicU42 = u42,
        AtomicU43 = u43, AtomicU44 = u44, AtomicU45 = u45, AtomicU46 = u46, AtomicU47 = u47,
        AtomicU48 = u48, AtomicU49 = u49, AtomicU50 = u50, AtomicU51 = u51, AtomicU52 = u52,
        AtomicU53 = u53, AtomicU54 = u54, AtomicU55 = u55, AtomicU56 = u56, AtomicU57 = u57,
        AtomicU58 = u58, AtomicU59 = u59, AtomicU60 = u60, AtomicU61 = u61, AtomicU62 = u62,
        AtomicU63 = u63
    }

    #[cfg $gate]
    #[cfg_attr(docsrs, doc(cfg $gate))]
    #[doc = concat!("An atomic `f64`, in ", $owner, "'s `", stringify!($cell), "`.")]
    pub type AtomicF64 = Atomic<f64>;
  };
  (i64 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicI33 = i33, AtomicI34 = i34, AtomicI35 = i35, AtomicI36 = i36, AtomicI37 = i37,
        AtomicI38 = i38, AtomicI39 = i39, AtomicI40 = i40, AtomicI41 = i41, AtomicI42 = i42,
        AtomicI43 = i43, AtomicI44 = i44, AtomicI45 = i45, AtomicI46 = i46, AtomicI47 = i47,
        AtomicI48 = i48, AtomicI49 = i49, AtomicI50 = i50, AtomicI51 = i51, AtomicI52 = i52,
        AtomicI53 = i53, AtomicI54 = i54, AtomicI55 = i55, AtomicI56 = i56, AtomicI57 = i57,
        AtomicI58 = i58, AtomicI59 = i59, AtomicI60 = i60, AtomicI61 = i61, AtomicI62 = i62,
        AtomicI63 = i63
    }
  };
  (u128 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicU65 = u65, AtomicU66 = u66, AtomicU67 = u67, AtomicU68 = u68, AtomicU69 = u69,
        AtomicU70 = u70, AtomicU71 = u71, AtomicU72 = u72, AtomicU73 = u73, AtomicU74 = u74,
        AtomicU75 = u75, AtomicU76 = u76, AtomicU77 = u77, AtomicU78 = u78, AtomicU79 = u79,
        AtomicU80 = u80, AtomicU81 = u81, AtomicU82 = u82, AtomicU83 = u83, AtomicU84 = u84,
        AtomicU85 = u85, AtomicU86 = u86, AtomicU87 = u87, AtomicU88 = u88, AtomicU89 = u89,
        AtomicU90 = u90, AtomicU91 = u91, AtomicU92 = u92, AtomicU93 = u93, AtomicU94 = u94,
        AtomicU95 = u95, AtomicU96 = u96, AtomicU97 = u97, AtomicU98 = u98, AtomicU99 = u99,
        AtomicU100 = u100, AtomicU101 = u101, AtomicU102 = u102, AtomicU103 = u103, AtomicU104 = u104,
        AtomicU105 = u105, AtomicU106 = u106, AtomicU107 = u107, AtomicU108 = u108, AtomicU109 = u109,
        AtomicU110 = u110, AtomicU111 = u111, AtomicU112 = u112, AtomicU113 = u113, AtomicU114 = u114,
        AtomicU115 = u115, AtomicU116 = u116, AtomicU117 = u117, AtomicU118 = u118, AtomicU119 = u119,
        AtomicU120 = u120, AtomicU121 = u121, AtomicU122 = u122, AtomicU123 = u123, AtomicU124 = u124,
        AtomicU125 = u125, AtomicU126 = u126, AtomicU127 = u127,
        AtomicF80 = f80, AtomicF128 = f128
    }
  };
  (i128 $gate:tt $owner:literal $cell:ident) => {
    atomic_aliases! {
      $gate $owner $cell:
        AtomicI65 = i65, AtomicI66 = i66, AtomicI67 = i67, AtomicI68 = i68, AtomicI69 = i69,
        AtomicI70 = i70, AtomicI71 = i71, AtomicI72 = i72, AtomicI73 = i73, AtomicI74 = i74,
        AtomicI75 = i75, AtomicI76 = i76, AtomicI77 = i77, AtomicI78 = i78, AtomicI79 = i79,
        AtomicI80 = i80, AtomicI81 = i81, AtomicI82 = i82, AtomicI83 = i83, AtomicI84 = i84,
        AtomicI85 = i85, AtomicI86 = i86, AtomicI87 = i87, AtomicI88 = i88, AtomicI89 = i89,
        AtomicI90 = i90, AtomicI91 = i91, AtomicI92 = i92, AtomicI93 = i93, AtomicI94 = i94,
        AtomicI95 = i95, AtomicI96 = i96, AtomicI97 = i97, AtomicI98 = i98, AtomicI99 = i99,
        AtomicI100 = i100, AtomicI101 = i101, AtomicI102 = i102, AtomicI103 = i103, AtomicI104 = i104,
        AtomicI105 = i105, AtomicI106 = i106, AtomicI107 = i107, AtomicI108 = i108, AtomicI109 = i109,
        AtomicI110 = i110, AtomicI111 = i111, AtomicI112 = i112, AtomicI113 = i113, AtomicI114 = i114,
        AtomicI115 = i115, AtomicI116 = i116, AtomicI117 = i117, AtomicI118 = i118, AtomicI119 = i119,
        AtomicI120 = i120, AtomicI121 = i121, AtomicI122 = i122, AtomicI123 = i123, AtomicI124 = i124,
        AtomicI125 = i125, AtomicI126 = i126, AtomicI127 = i127
    }
  };
}

cell_aliases!(u8 (target_has_atomic = "8") "core" AtomicU8);
cell_aliases!(i8 (target_has_atomic = "8") "core" AtomicI8);
cell_aliases!(u16 (target_has_atomic = "16") "core" AtomicU16);
cell_aliases!(i16 (target_has_atomic = "16") "core" AtomicI16);
cell_aliases!(u32 (target_has_atomic = "32") "core" AtomicU32);
cell_aliases!(i32 (target_has_atomic = "32") "core" AtomicI32);
cell_aliases!(u64 (target_has_atomic = "64") "core" AtomicU64);
cell_aliases!(i64 (target_has_atomic = "64") "core" AtomicI64);
cell_aliases!(
  u128 (all(feature = "portable-atomic", target_has_atomic = "ptr")) "`portable-atomic`" AtomicU128
);
cell_aliases!(
  i128 (all(feature = "portable-atomic", target_has_atomic = "ptr")) "`portable-atomic`" AtomicI128
);
portable_rows!(cell_aliases);
