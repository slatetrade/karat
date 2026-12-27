use core::{fmt, hash::Hasher};

use rkyv::Place;

use super::{ArchiveError, ArchiveValue, Bytes, Codec, order};
use crate::{Rounded, Saturating, Wrapping, layout::Token};

macro_rules! transparent {
  ($wrapper:ident<$inner:ident $(, $policy:ident)?>, $field:ident, $wrap:expr) => {
    impl<$inner: ArchiveValue, $($policy)?> Codec for $wrapper<$inner $(, $policy)?> {
      type Len = $inner::Len;
      type Comparison = $inner::Order;

      fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
        self.$field().write_field(out, token);
      }

      fn validate_field(bytes: &[u8], token: Token) -> Result<(), ArchiveError> {
        $inner::validate_field(bytes, token)
      }

      fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
        $inner::read_field(bytes, token).map($wrap)
      }

      fn compare_fields(a: &[u8], b: &[u8], token: Token) -> Self::Comparison {
        order::<$inner>($inner::compare_fields(a, b, token))
      }

      fn compare_value(a: &[u8], b: &Self, token: Token) -> Self::Comparison {
        order::<$inner>($inner::compare_value(a, b.$field(), token))
      }

      fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, token: Token) {
        $inner::hash_field(bytes, state, token);
      }

      fn fmt_field(
        bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, token: Token,
      ) -> fmt::Result {
        $inner::fmt_field(bytes, debug, f, token)
      }
    }
  };
}

transparent!(Rounded<T, P>, as_inner, Self::new);
transparent!(Wrapping<T>, as_ref, Self);
transparent!(Saturating<T>, as_ref, Self);
