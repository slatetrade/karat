//! Integration tests for optional Web3 codecs (`eip55`, `bs58`) and their `karat::serde` helper
//! modules (`eip55`, `eip55_strict`, `base58`).

#![cfg(any(feature = "eip55", feature = "bs58"))]

/// One of the `is_*` predicates of an error enum.
type Predicate<T> = fn(&T) -> bool;

#[cfg(feature = "eip55")]
mod eip55_codec {
  use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
  };
  use std::collections::{HashMap, hash_map::DefaultHasher};

  use karat::{
    Eip55Address, FixedHash, H160, ParseEip55Error, h,
    typenum::U160,
    web3::{Address, Eip55Address as Web3Eip55Address, ParseEip55Error as Web3ParseEip55Error},
  };

  use super::Predicate;

  /// Official EIP-55 specification vectors (all-caps, all-lower, mixed-case, Vitalik, zero, max).
  const EIP55_VECTORS: &[&str] = &[
    // All-caps valid EIP-55
    "0x52908400098527886E0F7030069857D2E4169EE7",
    "0x8617E340B3D01FA5F11F306F4090FD50E238070D",
    // All-lower valid EIP-55
    "0xde709f2102306220921060314715629080e2fb77",
    "0x27b1fdb04752bbc536007a920d24acb045561c26",
    // Mixed-case valid EIP-55
    "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
    "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
    "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
    "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
    // Vitalik, ZERO, and all-0xFF
    "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045",
    "0x0000000000000000000000000000000000000000",
    "0xFFfFfFffFFfffFFfFFfFFFFFffFFFffffFfFFFfF",
  ];

  #[test]
  fn each_parse_eip55_error_answers_its_own_predicate_alone() {
    let cases: [(ParseEip55Error, Predicate<ParseEip55Error>); 4] = [
      (ParseEip55Error::Prefix, ParseEip55Error::is_prefix),
      (ParseEip55Error::Length, ParseEip55Error::is_length),
      (
        ParseEip55Error::InvalidDigit,
        ParseEip55Error::is_invalid_digit,
      ),
      (ParseEip55Error::Checksum, ParseEip55Error::is_checksum),
    ];
    for (i, (value, _)) in cases.iter().enumerate() {
      for (j, (_, predicate)) in cases.iter().enumerate() {
        assert_eq!(predicate(value), i == j, "{value:?}, predicate {j}");
      }
    }
  }

  #[test]
  fn official_vectors_and_mutations() {
    for &expected in EIP55_VECTORS {
      let lower = expected.to_ascii_lowercase();
      let upper_digits = format!("0x{}", expected[2..].to_ascii_uppercase());
      let upper_prefix = format!("0X{}", &expected[2..]);
      let upper_all = expected.to_ascii_uppercase();

      let addr: Address = lower.parse().unwrap();
      let encoded: Web3Eip55Address = addr.to_eip55();
      assert_eq!(encoded.as_str(), expected);
      assert_eq!(encoded.as_bytes(), expected.as_bytes());
      assert_eq!(encoded.to_string(), expected);

      #[cfg(any(feature = "std", feature = "alloc"))]
      assert_eq!(addr.to_eip55_string(), expected);

      // Strict accepts exact checksummed input and rejects `0X` prefix.
      assert_eq!(H160::from_eip55_str(expected), Ok(addr));
      assert_eq!(
        H160::from_eip55_str(&upper_prefix),
        Err(Web3ParseEip55Error::Prefix)
      );

      // Lenient accepts exact mixed-case, all-lower, all-upper, and `0X` prefix.
      assert_eq!(H160::from_eip55_str_lenient(expected), Ok(addr));
      assert_eq!(H160::from_eip55_str_lenient(&lower), Ok(addr));
      assert_eq!(H160::from_eip55_str_lenient(&upper_digits), Ok(addr));
      assert_eq!(H160::from_eip55_str_lenient(&upper_prefix), Ok(addr));
      assert_eq!(H160::from_eip55_str_lenient(&upper_all), Ok(addr));

      // Flipping any single alphabetic character invalidates the strict checksum; if the mutated
      // string is still mixed-case, lenient rejects it too.
      let mut bytes = expected.as_bytes().to_vec();
      for i in 2..42 {
        if bytes[i].is_ascii_alphabetic() {
          let orig = bytes[i];
          bytes[i] = if orig.is_ascii_lowercase() {
            orig.to_ascii_uppercase()
          } else {
            orig.to_ascii_lowercase()
          };
          let mutated = core::str::from_utf8(&bytes).unwrap();
          assert_eq!(
            H160::from_eip55_str(mutated),
            Err(ParseEip55Error::Checksum),
            "strict failed to reject single-char mutation at {i}: {mutated}"
          );
          let has_lower = bytes[2..].iter().any(u8::is_ascii_lowercase);
          let has_upper = bytes[2..].iter().any(u8::is_ascii_uppercase);
          if has_lower && has_upper {
            assert_eq!(
              H160::from_eip55_str_lenient(mutated),
              Err(ParseEip55Error::Checksum),
              "lenient failed to reject mixed-case mutation at {i}: {mutated}"
            );
          } else {
            assert_eq!(H160::from_eip55_str_lenient(mutated), Ok(addr));
          }
          bytes[i] = orig;
        }
      }
    }
  }

  #[test]
  fn error_precedence_and_display() {
    // Prefix beats Length, InvalidDigit, and Checksum.
    assert_eq!(H160::from_eip55_str(""), Err(ParseEip55Error::Prefix));
    assert_eq!(H160::from_eip55_str("zz"), Err(ParseEip55Error::Prefix));
    assert_eq!(
      H160::from_eip55_str("5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"),
      Err(ParseEip55Error::Prefix)
    );
    assert_eq!(
      H160::from_eip55_str("0X0000000000000000000000000000000000000000"),
      Err(ParseEip55Error::Prefix)
    );
    assert_eq!(
      H160::from_eip55_str_lenient("5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"),
      Err(ParseEip55Error::Prefix)
    );

    // Length beats InvalidDigit and Checksum.
    assert_eq!(H160::from_eip55_str("0x"), Err(ParseEip55Error::Length));
    assert_eq!(H160::from_eip55_str("0xzzzz"), Err(ParseEip55Error::Length));
    assert_eq!(
      H160::from_eip55_str("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed00"),
      Err(ParseEip55Error::Length)
    );
    assert_eq!(
      H160::from_eip55_str_lenient("0X1234zz"),
      Err(ParseEip55Error::Length)
    );

    // InvalidDigit beats Checksum (including `_`, space, non-ASCII).
    for bad in [
      "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeG",
      "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeA_d",
      "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeA d",
      "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAé",
    ] {
      assert_eq!(
        H160::from_eip55_str(bad),
        Err(ParseEip55Error::InvalidDigit)
      );
      assert_eq!(
        H160::from_eip55_str_lenient(bad),
        Err(ParseEip55Error::InvalidDigit)
      );
    }

    // Strict rejects unchecksummed all-lower / all-upper when checksum requires mixed case.
    assert_eq!(
      H160::from_eip55_str("0xd8da6bf26964af9d7eed9e03e53415d37aa96045"),
      Err(ParseEip55Error::Checksum)
    );
    assert_eq!(
      H160::from_eip55_str("0xD8DA6BF26964AF9D7EED9E03E53415D37AA96045"),
      Err(ParseEip55Error::Checksum)
    );

    // Variant predicates and `core::error::Error` / `Display` checks.
    assert!(ParseEip55Error::Prefix.is_prefix());
    assert!(ParseEip55Error::Length.is_length());
    assert!(ParseEip55Error::InvalidDigit.is_invalid_digit());
    assert!(ParseEip55Error::Checksum.is_checksum());
    for err in [
      ParseEip55Error::Prefix,
      ParseEip55Error::Length,
      ParseEip55Error::InvalidDigit,
      ParseEip55Error::Checksum,
    ] {
      let _: &dyn core::error::Error = &err;
      assert!(!err.to_string().is_empty());
    }
  }

  #[test]
  fn eip55_address_traits_and_borrow_hash() {
    let a: H160 = h!("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed");
    let b: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
    let ea: Eip55Address = a.to_eip55();
    let eb: Eip55Address = b.to_eip55();

    // `Copy`, `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`.
    let ea_copy = ea;
    assert_eq!(ea, ea_copy);
    assert_eq!(ea.cmp(&eb), ea.as_str().cmp(eb.as_str()));
    assert!(ea < eb);

    // `Deref<Target = str>`, `AsRef<str>`, `AsRef<[u8]>`, `Borrow<str>`, `Display`, `Debug`.
    assert_eq!(&*ea, "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed");
    assert_eq!(AsRef::<str>::as_ref(&ea), ea.as_str());
    assert_eq!(AsRef::<[u8]>::as_ref(&ea), ea.as_bytes());
    let borrowed: &str = ea.borrow();
    assert_eq!(borrowed, ea.as_str());
    assert_eq!(format!("{ea}"), ea.as_str());
    assert_eq!(format!("{ea:?}"), format!("{:?}", ea.as_str()));
    assert_eq!(format!("{ea:_>44}"), format!("__{}", ea.as_str()));

    // `Hash` matches `str` so `HashMap<Eip55Address, V>::get(&str)` works via `Borrow<str>`.
    let hash_addr = {
      let mut h = DefaultHasher::new();
      ea.hash(&mut h);
      h.finish()
    };
    let hash_str = {
      let mut h = DefaultHasher::new();
      ea.as_str().hash(&mut h);
      h.finish()
    };
    assert_eq!(hash_addr, hash_str);

    let mut map = HashMap::new();
    map.insert(ea, 42u32);
    assert_eq!(
      map.get("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"),
      Some(&42)
    );
    assert_eq!(map.get("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"), None);
  }

  #[test]
  fn eip55_all_storages() {
    const VITALIK: &str = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
    let expected = H160::from_eip55_str(VITALIK).unwrap();

    // Word and over-sized byte array inline storages.
    let w64 = FixedHash::<U160, [u64; 3]>::from_eip55_str(VITALIK).unwrap();
    assert_eq!(w64.to_eip55().as_str(), VITALIK);
    assert_eq!(w64.to_be_bytes(), expected.to_be_bytes());
    assert_eq!(
      FixedHash::<U160, [u64; 3]>::from_eip55_str_lenient(&VITALIK.to_ascii_lowercase()),
      Ok(w64)
    );

    let w32 = FixedHash::<U160, [u32; 5]>::from_eip55_str(VITALIK).unwrap();
    assert_eq!(w32.to_eip55().as_str(), VITALIK);

    let w16 = FixedHash::<U160, [u16; 10]>::from_eip55_str(VITALIK).unwrap();
    assert_eq!(w16.to_eip55().as_str(), VITALIK);

    let w128 = FixedHash::<U160, [u128; 2]>::from_eip55_str(VITALIK).unwrap();
    assert_eq!(w128.to_eip55().as_str(), VITALIK);

    let padded = FixedHash::<U160, [u8; 32]>::from_eip55_str(VITALIK).unwrap();
    assert_eq!(padded.to_eip55().as_str(), VITALIK);

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use std::{rc::Rc, sync::Arc};

      let boxed = FixedHash::<U160, Box<[u8; 20]>>::from_eip55_str(VITALIK).unwrap();
      assert_eq!(boxed.to_eip55_string(), VITALIK);
      let boxed_w = FixedHash::<U160, Box<[u64; 3]>>::from_eip55_str(VITALIK).unwrap();
      assert_eq!(boxed_w.to_eip55_string(), VITALIK);
      let rc = FixedHash::<U160, Rc<[u8; 20]>>::from_eip55_str(VITALIK).unwrap();
      assert_eq!(rc.to_eip55_string(), VITALIK);
      let arc = FixedHash::<U160, Arc<[u64; 3]>>::from_eip55_str(VITALIK).unwrap();
      assert_eq!(arc.to_eip55_string(), VITALIK);
    }

    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    {
      let tarc = FixedHash::<U160, triomphe::Arc<[u8; 20]>>::from_eip55_str(VITALIK).unwrap();
      assert_eq!(tarc.to_eip55().as_str(), VITALIK);
    }
  }
}

#[cfg(feature = "bs58")]
mod base58_codec {
  use karat::{
    B8, B32, B128, B2048, FixedBytes, FixedHash, H1, H20, H160, H256, H264, H512, H520,
    ParseBase58Error, b, h,
    typenum::{U0, U1, U8, U12, U130, U256, U8192, U65536, U131072, U262144},
    web3::{
      Base58Display as Web3Base58Display, Bloom, EthSignature,
      ParseBase58Error as Web3ParseBase58Error, Pubkey, Signature,
    },
  };

  use super::Predicate;

  const SOL_TOKEN_HEX: &str = "0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9";
  const SOL_TOKEN_B58: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";

  const SOL_WSOL_HEX: &str = "0x069b8857feab8184fb687f634618c035dac439dc1aeb3b5598a0f00000000001";
  const SOL_WSOL_B58: &str = "So11111111111111111111111111111111111111112";

  const SOL_CLOCK_HEX: &str = "0x06a7d51718c774c928566398691d5eb68b5eb8a39b4b6d5c73555b2100000000";
  const SOL_CLOCK_B58: &str = "SysvarC1ock11111111111111111111111111111111";

  const SOL_SIG_HEX: &str = concat!(
    "0xe069ef2fbe487298f22ffecbed57a45de555160d7152f1f9c3269cde05e428fc",
    "aa5e622f727c45cbd5446af507ae6394cab8e3a4e0787289698822583b479c0f"
  );
  const SOL_SIG_B58: &str =
    "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";

  const H256_FF_B58: &str = "JEKNVnkbo3jma5nREBBJCDoXFVeKkD56V3xKrvRmWxFG";
  const H256_LEAD0_B58: &str = "1113diW7pnisfdBvHTXP7wvW5k5Ky1e5DVuF7aXQtv";
  const H512_FF_B58: &str =
    "67rpwLCuS5DGA8KGZXKsVQ7dnPb9goRLoKfgGbLfQg9WoLUgNY77E2jT11fem3coV9nAkguBACzrU1iyZM4B8roQ";
  const H512_SAMPLE_B58: &str =
    "1GMkH3brNXiNNs1tiFZHu4yZSRrzJwxi5wB9bHFtMinfCXNnR1adh8Vo8NTheK4evneedH4qmvjeqcBBNAefgS";
  const H520_FF_B58: &str =
    "PbGvaomYRfb7uHHdgYrHrM2HMLhjLftSPTPiKpZnXVnaXWyAn4HxUWeMm3wbfQZ2BFkN3q7HqdxMLECGdmX1jgorv";

  #[test]
  fn each_parse_base58_error_answers_its_own_predicate_alone() {
    let cases: [(ParseBase58Error, Predicate<ParseBase58Error>); 3] = [
      (
        ParseBase58Error::InvalidCharacter,
        ParseBase58Error::is_invalid_character,
      ),
      (ParseBase58Error::Length, ParseBase58Error::is_length),
      (ParseBase58Error::Overflow, ParseBase58Error::is_overflow),
    ];
    for (i, (value, _)) in cases.iter().enumerate() {
      for (j, (_, predicate)) in cases.iter().enumerate() {
        assert_eq!(predicate(value), i == j, "{value:?}, predicate {j}");
      }
    }
  }

  #[test]
  fn solana_pubkey_signature_and_leading_zeros() {
    // Solana System Program (`[0u8; 32]` -> 32 `'1'`s).
    let sys_b58 = "1".repeat(32);
    assert_eq!(format!("{}", Pubkey::ZERO.fmt_base58()), sys_b58);
    assert_eq!(Pubkey::from_base58_str(&sys_b58), Ok(Pubkey::ZERO));

    // Well-known Solana Pubkeys (both `FixedHash` and `FixedBytes`).
    for (hex, expected) in [
      (SOL_TOKEN_HEX, SOL_TOKEN_B58),
      (SOL_WSOL_HEX, SOL_WSOL_B58),
      (SOL_CLOCK_HEX, SOL_CLOCK_B58),
    ] {
      let pk: Pubkey = hex.parse().unwrap();
      let disp: Web3Base58Display<'_, Pubkey> = pk.fmt_base58();
      let disp_copy = disp;
      assert_eq!(format!("{disp}"), expected);
      assert_eq!(format!("{disp_copy:?}"), expected);
      assert_eq!(Pubkey::from_base58_str(expected), Ok(pk));

      let raw = *pk.as_fixed_bytes();
      assert_eq!(format!("{}", raw.fmt_base58()), expected);
      assert_eq!(FixedBytes::<U256>::from_base58_str(expected), Ok(raw));

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        assert_eq!(pk.to_base58_string(), expected);
        assert_eq!(raw.to_base58_string(), expected);
      }
    }

    // All-0xFF and leading-zero-preserving `H256`.
    let ff = H256::repeat_byte(0xff);
    assert_eq!(format!("{}", ff.fmt_base58()), H256_FF_B58);
    assert_eq!(H256::from_base58_str(H256_FF_B58), Ok(ff));

    let mut lead_bytes = [0u8; 32];
    lead_bytes[3] = 0x01;
    lead_bytes[31] = 0xff;
    let lead = H256::from_be_bytes(lead_bytes);
    assert_eq!(format!("{}", lead.fmt_base58()), H256_LEAD0_B58);
    assert_eq!(H256::from_base58_str(H256_LEAD0_B58), Ok(lead));

    // Solana 64-byte Signature (`H512`), zero, max, and leading-zero sample.
    let sig: Signature = SOL_SIG_HEX.parse().unwrap();
    assert_eq!(format!("{}", sig.fmt_base58()), SOL_SIG_B58);
    assert_eq!(Signature::from_base58_str(SOL_SIG_B58), Ok(sig));

    let zero64 = "1".repeat(64);
    assert_eq!(format!("{}", H512::ZERO.fmt_base58()), zero64);
    assert_eq!(H512::from_base58_str(&zero64), Ok(H512::ZERO));

    let ff64 = H512::repeat_byte(0xff);
    assert_eq!(format!("{}", ff64.fmt_base58()), H512_FF_B58);
    assert_eq!(H512::from_base58_str(H512_FF_B58), Ok(ff64));

    let sample64 = H512::from_be_bytes(core::array::from_fn(|i| i as u8));
    assert_eq!(format!("{}", sample64.fmt_base58()), H512_SAMPLE_B58);
    assert_eq!(H512::from_base58_str(H512_SAMPLE_B58), Ok(sample64));

    // `H520` / `EthSignature` (65 bytes, max 89 Base58 chars).
    let ff65 = EthSignature::repeat_byte(0xff);
    assert_eq!(format!("{}", ff65.fmt_base58()), H520_FF_B58);
    assert_eq!(H520::from_base58_str(H520_FF_B58), Ok(ff65));

    // Additional native and wire-order byte widths.
    let v32: B32 = b!("0x00000001");
    assert_eq!(format!("{}", v32.fmt_base58()), "1112");
    assert_eq!(B32::from_base58_str("1112"), Ok(v32));

    let v8 = B8::from_be_bytes([0xff]);
    assert_eq!(format!("{}", v8.fmt_base58()), "5Q");
    assert_eq!(B8::from_base58_str("5Q"), Ok(v8));

    let v128 = B128::repeat_byte(0x42);
    let s128 = format!("{}", v128.fmt_base58());
    assert_eq!(B128::from_base58_str(&s128), Ok(v128));

    let v160: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
    let s160 = format!("{}", v160.fmt_base58());
    assert_eq!(H160::from_base58_str(&s160), Ok(v160));

    let v264 = H264::repeat_byte(0x02);
    let s264 = format!("{}", v264.fmt_base58());
    assert_eq!(H264::from_base58_str(&s264), Ok(v264));
  }

  #[test]
  fn zero_bit_partial_widths_and_formatting_padding() {
    // `U0` formats as `""` and only parses `""`.
    let z_bytes = FixedBytes::<U0>::ZERO;
    let z_hash = FixedHash::<U0>::ZERO;
    assert_eq!(format!("{}", z_bytes.fmt_base58()), "");
    assert_eq!(format!("{}", z_hash.fmt_base58()), "");
    assert_eq!(format!("{:_>4}", z_bytes.fmt_base58()), "____");
    assert_eq!(FixedBytes::<U0>::from_base58_str(""), Ok(z_bytes));
    assert_eq!(FixedHash::<U0>::from_base58_str(""), Ok(z_hash));
    assert_eq!(
      FixedBytes::<U0>::from_base58_str("1"),
      Err(ParseBase58Error::Length)
    );
    assert_eq!(
      FixedHash::<U0>::from_base58_str("2"),
      Err(ParseBase58Error::Length)
    );
    assert_eq!(
      FixedBytes::<U0>::from_base58_str("20"),
      Err(ParseBase58Error::InvalidCharacter)
    );

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      assert_eq!(z_bytes.to_base58_string(), "");
      assert_eq!(z_hash.to_base58_string(), "");
    }

    // Formatter padding, alignment, and fill on `Base58Display`.
    let v32: B32 = b!("0x00000001");
    assert_eq!(format!("{:_>8}", v32.fmt_base58()), "____1112");
    assert_eq!(format!("{:_<8}", v32.fmt_base58()), "1112____");
    assert_eq!(format!("{:_^8}", v32.fmt_base58()), "__1112__");
    assert_eq!(format!("{:8}", v32.fmt_base58()), "    1112");
    assert_eq!(format!("{:_>8?}", v32.fmt_base58()), "____1112");

    // Partial-byte widths: `U1`, `U12`, `U20`, `U130`.
    assert_eq!(
      FixedBytes::<U1>::from_base58_str("1"),
      Ok(FixedBytes::<U1>::ZERO)
    );
    let u1_one: FixedBytes<U1> = "0x01".parse().unwrap();
    assert_eq!(format!("{}", u1_one.fmt_base58()), "2");
    assert_eq!(FixedBytes::<U1>::from_base58_str("2"), Ok(u1_one));
    assert_eq!(
      FixedBytes::<U1>::from_base58_str("3"),
      Err(ParseBase58Error::Overflow)
    );
    assert_eq!(H1::from_base58_str("5Q"), Err(ParseBase58Error::Overflow));
    assert_eq!(H1::from_base58_str("5R"), Err(ParseBase58Error::Length));

    let u12_max: FixedBytes<U12> = "0x0fff".parse().unwrap();
    assert_eq!(format!("{}", u12_max.fmt_base58()), "2Dc");
    assert_eq!(FixedBytes::<U12>::from_base58_str("2Dc"), Ok(u12_max));
    assert_eq!(
      FixedBytes::<U12>::from_base58_str("2Dd"),
      Err(ParseBase58Error::Overflow)
    );

    let h20_max: H20 = "0x0fffff".parse().unwrap();
    assert_eq!(format!("{}", h20_max.fmt_base58()), "6Nht");
    assert_eq!(H20::from_base58_str("6Nht"), Ok(h20_max));
    assert_eq!(
      H20::from_base58_str("6Nhu"),
      Err(ParseBase58Error::Overflow)
    );

    let h130_ok: FixedHash<U130> = "0x03aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".parse().unwrap();
    assert_eq!(
      format!("{}", h130_ok.fmt_base58()),
      "2zup8XQppfmaf5iy4tTFMG5"
    );
    assert_eq!(
      FixedHash::<U130>::from_base58_str("2zup8XQppfmaf5iy4tTFMG5"),
      Ok(h130_ok)
    );
    assert_eq!(
      FixedHash::<U130>::from_base58_str("3BSygqzdMNCizMyKyy8YUNj"),
      Err(ParseBase58Error::Overflow)
    );
  }

  #[test]
  fn error_precedence_and_display() {
    // Invalid characters take precedence even in oversized or undersized strings.
    for bad in [
      "0",
      "O",
      "I",
      "l",
      " ",
      "1110",
      "zzzzzzzzzzzzzzzzzzzz0",
      "111é",
      "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5D0",
    ] {
      assert_eq!(
        B32::from_base58_str(bad),
        Err(Web3ParseBase58Error::InvalidCharacter),
        "expected InvalidCharacter for {bad:?}"
      );
      assert_eq!(
        H256::from_base58_str(bad),
        Err(ParseBase58Error::InvalidCharacter),
        "expected InvalidCharacter for {bad:?}"
      );
    }

    // Wrong decoded byte lengths (too short, too long, missing leading `'1'`, surplus `'1'`).
    for bad in ["", "111", "11111", "2222", "zzzzzz", "zzzzzzzzzzzz"] {
      assert_eq!(
        B32::from_base58_str(bad),
        Err(ParseBase58Error::Length),
        "expected Length for {bad:?}"
      );
    }
    assert_eq!(
      H256::from_base58_str(&"1".repeat(31)),
      Err(ParseBase58Error::Length)
    );
    assert_eq!(
      H256::from_base58_str(&"1".repeat(33)),
      Err(ParseBase58Error::Length)
    );
    assert_eq!(
      H256::from_base58_str(&"z".repeat(44)),
      Err(ParseBase58Error::Length)
    );

    assert!(ParseBase58Error::InvalidCharacter.is_invalid_character());
    assert!(ParseBase58Error::Length.is_length());
    assert!(ParseBase58Error::Overflow.is_overflow());
    for err in [
      ParseBase58Error::InvalidCharacter,
      ParseBase58Error::Length,
      ParseBase58Error::Overflow,
    ] {
      let _: &dyn core::error::Error = &err;
      assert!(!err.to_string().is_empty());
    }
  }

  #[test]
  fn wide_widths_and_all_storages() {
    // `B2048` / `Bloom` (256 bytes).
    let bloom = Bloom::repeat_byte(0x5a);
    let bloom_str = format!("{}", bloom.fmt_base58());
    assert_eq!(bloom_str.len(), 350);
    assert!(bloom_str.starts_with("5BDAj6EL5pQoae8F"));
    assert!(bloom_str.ends_with("mBWHxdStxQaBBXcd"));
    assert_eq!(B2048::from_base58_str(&bloom_str), Ok(bloom));
    assert_eq!(
      B2048::from_base58_str(&format!("{bloom_str}1")),
      Err(ParseBase58Error::Length)
    );

    let bloom_zero_str = "1".repeat(256);
    assert_eq!(format!("{}", Bloom::ZERO.fmt_base58()), bloom_zero_str);
    assert_eq!(Bloom::from_base58_str(&bloom_zero_str), Ok(Bloom::ZERO));

    // `U8192` (1024 bytes, sparse so fast under debug/sanitizers).
    let mut raw_1024 = [0u8; 1024];
    raw_1024[1022] = 0x12;
    raw_1024[1023] = 0x34;
    let wide_1024 = FixedBytes::<U8192>::from_be_bytes(raw_1024);
    let s1024 = format!("{}", wide_1024.fmt_base58());
    assert_eq!(FixedBytes::<U8192>::from_base58_str(&s1024), Ok(wide_1024));

    // `U65536` (8192 bytes, sparse so fast under debug/sanitizers).
    let mut raw_8192 = [0u8; 8192];
    raw_8192[8190] = 0xab;
    raw_8192[8191] = 0xcd;
    let wide_8192 = FixedBytes::<U65536>::try_from_slice(&raw_8192).unwrap();
    let s8192 = format!("{}", wide_8192.fmt_base58());
    assert_eq!(FixedBytes::<U65536>::from_base58_str(&s8192), Ok(wide_8192));

    // Alternative inline storage (`[u8; 32]` vs default `[u64; 4]`).
    let pk_arr = FixedHash::<U256, [u8; 32]>::from_base58_str(SOL_TOKEN_B58).unwrap();
    assert_eq!(format!("{}", pk_arr.fmt_base58()), SOL_TOKEN_B58);

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use std::{rc::Rc, sync::Arc};

      use karat::web3::BoxedBloom;

      let bbloom = BoxedBloom::from_base58_str(&bloom_str).unwrap();
      assert_eq!(bbloom.to_base58_string(), bloom_str);

      let bpk = FixedHash::<U256, Box<[u64; 4]>>::from_base58_str(SOL_TOKEN_B58).unwrap();
      assert_eq!(bpk.to_base58_string(), SOL_TOKEN_B58);

      let rcpk = FixedHash::<U256, Rc<[u8; 32]>>::from_base58_str(SOL_TOKEN_B58).unwrap();
      assert_eq!(rcpk.to_base58_string(), SOL_TOKEN_B58);

      let arcpk = FixedHash::<U256, Arc<[u64; 4]>>::from_base58_str(SOL_TOKEN_B58).unwrap();
      assert_eq!(arcpk.to_base58_string(), SOL_TOKEN_B58);
    }

    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    {
      let tpk = FixedHash::<U256, triomphe::Arc<[u64; 4]>>::from_base58_str(SOL_TOKEN_B58).unwrap();
      assert_eq!(format!("{}", tpk.fmt_base58()), SOL_TOKEN_B58);
    }
  }

  /// No width fails to encode or panics on decoding, in a build without a heap as in one with it.
  #[test]
  fn base58_has_no_width_limit() {
    let value = FixedBytes::<U131072, [u64; 2048]>::ZERO;
    assert_eq!(value.fmt_base58().to_string(), "1".repeat(16_384));
    let text = "1".repeat(32_768);
    let decoded = FixedBytes::<U262144, [u64; 4096]>::from_base58_str(&text).unwrap();
    assert!(decoded.is_zero());
    assert_eq!(
      FixedBytes::<U262144, [u64; 4096]>::from_base58_str(&text[1..]),
      Err(ParseBase58Error::Length)
    );
  }

  /// Every byte has a text that fits the buffer of the smallest storage, two characters.
  #[test]
  fn base58_of_every_byte() {
    for byte in 0..=u8::MAX {
      let value = B8::from_be_bytes([byte]);
      let text = value.fmt_base58().to_string();
      assert_eq!(text.len(), if byte < 58 { 1 } else { 2 }, "{byte}");
      assert_eq!(B8::from_base58_str(&text), Ok(value));
      let array = FixedBytes::<U8, [u8; 1]>::from_base58_str(&text).unwrap();
      assert_eq!(array.fmt_base58().to_string(), text);
    }
  }
}

#[cfg(all(feature = "serde", any(feature = "eip55", feature = "bs58")))]
mod serde_support {
  use std::io;

  /// Encodes every ASCII byte in `text` as a JSON `\u00XX` escape sequence.
  pub(super) fn escape_json_str(text: &str) -> String {
    let mut out = String::from("\"");
    for byte in text.bytes() {
      out.push_str(&format!("\\u{byte:04x}"));
    }
    out.push('"');
    out
  }

  /// Reader that yields its bytes and then fails with `ConnectionReset`.
  pub(super) struct FailingReader(pub(super) &'static [u8]);

  impl io::Read for FailingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
      if self.0.is_empty() {
        return Err(io::Error::new(io::ErrorKind::ConnectionReset, "dropped"));
      }
      let len = buf.len().min(self.0.len());
      let (head, rest) = self.0.split_at(len);
      buf[..len].copy_from_slice(head);
      self.0 = rest;
      Ok(len)
    }
  }
}

#[cfg(all(feature = "serde", feature = "eip55"))]
mod eip55_serde {
  use std::io;

  use karat::{
    FixedHash, H160, h,
    serde::{eip55, eip55_strict},
    typenum::U160,
  };
  use serde_json::error::Category;
  use serde_test::{
    Compact, Configure, Readable, Token, assert_de_tokens, assert_de_tokens_error, assert_tokens,
  };

  use super::serde_support::{FailingReader, escape_json_str};

  const EIP55_EXPECTED: &str = "expected an EIP-55 address string";
  const VITALIK: &str = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
  const VITALIK_LOWER: &str = "0xd8da6bf26964af9d7eed9e03e53415d37aa96045";
  const VITALIK_UPPER: &str = "0xD8DA6BF26964AF9D7EED9E03E53415D37AA96045";
  const VITALIK_UPPER_PREFIX: &str = "0Xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
  const VITALIK_BAD_MIXED: &str = "0xd8da6BF26964aF9D7eEd9e03E53415D37aA96045";

  #[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  struct LenientWrap<T: eip55::Eip55> {
    #[serde(with = "karat::serde::eip55::required")]
    req: T,
    #[serde(default, with = "karat::serde::eip55::optional")]
    opt: Option<T>,
  }

  #[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  struct StrictWrap<T: eip55_strict::Eip55Strict> {
    #[serde(with = "karat::serde::eip55_strict::required")]
    req: T,
    #[serde(default, with = "karat::serde::eip55_strict::optional")]
    opt: Option<T>,
  }

  #[derive(Clone, Copy, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full")]
  struct SingleLenient(#[serde(with = "karat::serde::eip55::required")] H160);

  #[derive(Clone, Copy, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full")]
  struct SingleStrict(#[serde(with = "karat::serde::eip55_strict::required")] H160);

  #[test]
  fn eip55_lenient_and_strict_round_trip() {
    let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
    let some_len = LenientWrap {
      req: addr,
      opt: Some(addr),
    };
    let none_len = LenientWrap {
      req: addr,
      opt: None,
    };

    let json = serde_json::to_string(&some_len).unwrap();
    assert_eq!(json, format!(r#"{{"req":"{VITALIK}","opt":"{VITALIK}"}}"#));
    assert_eq!(
      serde_json::from_str::<LenientWrap<H160>>(&json).unwrap(),
      some_len
    );
    assert_eq!(
      serde_json::from_reader::<_, LenientWrap<H160>>(json.as_bytes()).unwrap(),
      some_len
    );
    let escaped = format!(
      r#"{{"req":{},"opt":{}}}"#,
      escape_json_str(VITALIK_LOWER),
      escape_json_str(VITALIK_UPPER)
    );
    assert_eq!(
      serde_json::from_str::<LenientWrap<H160>>(&escaped).unwrap(),
      some_len
    );
    let val = serde_json::to_value(&some_len).unwrap();
    assert_eq!(
      serde_json::from_value::<LenientWrap<H160>>(val).unwrap(),
      some_len
    );

    // Lenient accepts `0X` prefix, all-lower, all-upper, `null`, and missing field.
    let upper_pref = format!(r#"{{"req":"{VITALIK_UPPER_PREFIX}","opt":null}}"#);
    assert_eq!(
      serde_json::from_str::<LenientWrap<H160>>(&upper_pref).unwrap(),
      none_len
    );
    let missing = format!(r#"{{"req":"{VITALIK_LOWER}"}}"#);
    assert_eq!(
      serde_json::from_str::<LenientWrap<H160>>(&missing).unwrap(),
      none_len
    );

    // Postcard writes the identical EIP-55 string (no `is_human_readable()` branching).
    let wire = postcard::to_stdvec(&some_len).unwrap();
    assert_eq!(
      wire,
      postcard::to_stdvec(&(VITALIK, Some(VITALIK))).unwrap()
    );
    assert_eq!(
      postcard::from_bytes::<LenientWrap<H160>>(&wire).unwrap(),
      some_len
    );
    let wire_none = postcard::to_stdvec(&none_len).unwrap();
    assert_eq!(
      postcard::from_bytes::<LenientWrap<H160>>(&wire_none).unwrap(),
      none_len
    );

    // Strict round-trips on exact EIP-55 across JSON, escaped, reader, Value, and postcard.
    let some_strict = StrictWrap {
      req: addr,
      opt: Some(addr),
    };
    let none_strict = StrictWrap {
      req: addr,
      opt: None,
    };
    let sjson = serde_json::to_string(&some_strict).unwrap();
    assert_eq!(sjson, json);
    assert_eq!(
      serde_json::from_str::<StrictWrap<H160>>(&sjson).unwrap(),
      some_strict
    );
    assert_eq!(
      serde_json::from_reader::<_, StrictWrap<H160>>(sjson.as_bytes()).unwrap(),
      some_strict
    );
    let sescaped = format!(
      r#"{{"req":{},"opt":{}}}"#,
      escape_json_str(VITALIK),
      escape_json_str(VITALIK)
    );
    assert_eq!(
      serde_json::from_str::<StrictWrap<H160>>(&sescaped).unwrap(),
      some_strict
    );
    let sval = serde_json::to_value(&some_strict).unwrap();
    assert_eq!(
      serde_json::from_value::<StrictWrap<H160>>(sval).unwrap(),
      some_strict
    );
    assert_eq!(
      serde_json::from_str::<StrictWrap<H160>>(&format!(r#"{{"req":"{VITALIK}"}}"#)).unwrap(),
      none_strict
    );
    let swire = postcard::to_stdvec(&some_strict).unwrap();
    assert_eq!(swire, wire);
    assert_eq!(
      postcard::from_bytes::<StrictWrap<H160>>(&swire).unwrap(),
      some_strict
    );

    // Word-array `[u64; 3]` storage works identically.
    let w64 = FixedHash::<U160, [u64; 3]>::from_eip55_str(VITALIK).unwrap();
    let wwrap = StrictWrap {
      req: w64,
      opt: Some(w64),
    };
    let wjson = serde_json::to_string(&wwrap).unwrap();
    assert_eq!(wjson, json);
    assert_eq!(
      serde_json::from_str::<StrictWrap<FixedHash<U160, [u64; 3]>>>(&wjson).unwrap(),
      wwrap
    );
  }

  #[test]
  fn eip55_untagged_enum_flatten_and_serde_test_tokens() {
    let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full", untagged)]
    enum Entry {
      Strict(#[serde(with = "karat::serde::eip55_strict::required")] H160),
      Lenient(#[serde(with = "karat::serde::eip55::required")] H160),
      Other(String),
    }

    // Checksummed selects `Strict`; lowercase selects `Lenient`; invalid falls through to `Other`.
    assert_eq!(
      serde_json::from_str::<Entry>(&format!("\"{VITALIK}\"")).unwrap(),
      Entry::Strict(addr)
    );
    assert_eq!(
      serde_json::from_str::<Entry>(&format!("\"{VITALIK_LOWER}\"")).unwrap(),
      Entry::Lenient(addr)
    );
    assert_eq!(
      serde_json::from_str::<Entry>(&format!("\"{VITALIK_BAD_MIXED}\"")).unwrap(),
      Entry::Other(String::from(VITALIK_BAD_MIXED))
    );

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full")]
    struct Inner {
      #[serde(with = "karat::serde::eip55::optional")]
      addr: Option<H160>,
    }

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full")]
    struct Outer {
      id: u32,
      #[serde(flatten)]
      inner: Inner,
    }

    for opt in [Some(addr), None] {
      let outer = Outer {
        id: 1,
        inner: Inner { addr: opt },
      };
      let json = serde_json::to_string(&outer).unwrap();
      assert_eq!(serde_json::from_str::<Outer>(&json).unwrap(), outer);
    }

    // `serde_test` Readable & Compact tokens are identical.
    let single = SingleStrict(addr);
    let tokens = [
      Token::NewtypeStruct {
        name: "SingleStrict",
      },
      Token::Str(VITALIK),
    ];
    assert_tokens(&single.readable(), &tokens);
    assert_tokens(&single.compact(), &tokens);
    assert_de_tokens(
      &SingleLenient(addr).readable(),
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str(VITALIK_LOWER),
      ],
    );
    assert_de_tokens(
      &SingleLenient(addr).compact(),
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str(VITALIK_UPPER),
      ],
    );
  }

  #[test]
  fn eip55_negative_cases_and_redaction() {
    // Strict rejects lowercase, uppercase, `0X`, and bad mixed-case.
    for bad in [VITALIK_LOWER, VITALIK_UPPER, VITALIK_BAD_MIXED] {
      assert_de_tokens_error::<SingleStrict>(
        &[
          Token::NewtypeStruct {
            name: "SingleStrict",
          },
          Token::Str(bad),
        ],
        "invalid EIP-55 address checksum",
      );
    }
    assert_de_tokens_error::<SingleStrict>(
      &[
        Token::NewtypeStruct {
          name: "SingleStrict",
        },
        Token::Str(VITALIK_UPPER_PREFIX),
      ],
      "EIP-55 address without the 0x prefix",
    );

    // Lenient rejects bad mixed-case, missing prefix, wrong length, invalid digit.
    assert_de_tokens_error::<SingleLenient>(
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str(VITALIK_BAD_MIXED),
      ],
      "invalid EIP-55 address checksum",
    );
    assert_de_tokens_error::<SingleLenient>(
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str(&VITALIK[2..]),
      ],
      "EIP-55 address without the 0x prefix",
    );
    assert_de_tokens_error::<SingleLenient>(
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str("0x1234"),
      ],
      "EIP-55 address does not have 40 hexadecimal digits",
    );
    assert_de_tokens_error::<SingleLenient>(
      &[
        Token::NewtypeStruct {
          name: "SingleLenient",
        },
        Token::Str("0xd8da6bf26964af9d7eed9e03e53415d37aa9604g"),
      ],
      "invalid hexadecimal digit in EIP-55 address",
    );

    // Non-string inputs get fixed input-redacting message.
    for tokens in [
      &[
        Token::NewtypeStruct {
          name: "SingleStrict",
        },
        Token::Bool(true),
      ][..],
      &[
        Token::NewtypeStruct {
          name: "SingleStrict",
        },
        Token::U64(987_654),
      ],
      &[
        Token::NewtypeStruct {
          name: "SingleStrict",
        },
        Token::Bytes(&[1, 2, 3, 4]),
      ],
      &[
        Token::NewtypeStruct {
          name: "SingleStrict",
        },
        Token::Unit,
      ],
    ] {
      assert_de_tokens_error::<Readable<SingleStrict>>(tokens, EIP55_EXPECTED);
      assert_de_tokens_error::<Compact<SingleStrict>>(tokens, EIP55_EXPECTED);
    }
    for bad_json in ["123456", "true", "null", "[1,2]", r#"{"a":1}"#] {
      let err = serde_json::from_str::<SingleLenient>(bad_json).unwrap_err();
      assert_eq!(err.to_string(), EIP55_EXPECTED, "{bad_json}");
      assert_eq!(err.classify(), Category::Data, "{bad_json}");
      let err_s = serde_json::from_str::<SingleStrict>(bad_json).unwrap_err();
      assert_eq!(err_s.to_string(), EIP55_EXPECTED, "{bad_json}");
    }

    // Format errors pass through with original category.
    let eof = serde_json::from_str::<SingleStrict>("\"0xd8da").unwrap_err();
    assert_eq!(eof.classify(), Category::Eof);
    let io_err = serde_json::from_reader::<_, SingleStrict>(FailingReader(b"\"0xd8")).unwrap_err();
    assert_eq!(io_err.classify(), Category::Io);
    assert_eq!(io_err.io_error_kind(), Some(io::ErrorKind::ConnectionReset));
  }
}

#[cfg(all(feature = "serde", feature = "bs58"))]
mod base58_serde {
  use core::fmt::Debug;
  use std::io;

  use karat::{
    B32, B2048, FixedBytes, FixedHash, H1, H20, H160, H256, H512, H520, b, h,
    serde::base58,
    typenum::{U0, U1, U12},
    web3::{Bloom, EthSignature, Pubkey, Signature},
  };
  use serde_json::error::Category;
  use serde_test::{Compact, Configure, Readable, Token, assert_de_tokens_error, assert_tokens};

  use super::serde_support::{FailingReader, escape_json_str};

  const BASE58_EXPECTED: &str = "expected a Base58 string";
  const SOL_TOKEN_HEX: &str = "0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9";
  const SOL_TOKEN_B58: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
  const SOL_SIG_HEX: &str = concat!(
    "0xe069ef2fbe487298f22ffecbed57a45de555160d7152f1f9c3269cde05e428fc",
    "aa5e622f727c45cbd5446af507ae6394cab8e3a4e0787289698822583b479c0f"
  );
  const SOL_SIG_B58: &str =
    "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";

  #[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  struct Base58Wrap<T: base58::Base58> {
    #[serde(with = "karat::serde::base58::required")]
    req: T,
    #[serde(default, with = "karat::serde::base58::optional")]
    opt: Option<T>,
  }

  #[derive(Clone, Copy, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  struct SingleBase58<T: base58::Base58>(#[serde(with = "karat::serde::base58::required")] T);

  #[inline(never)]
  fn check_base58_helper<T>(value: T, expected: &str)
  where
    T: base58::Base58 + Debug + PartialEq + Eq + Clone,
  {
    let some_wrap = Base58Wrap {
      req: value.clone(),
      opt: Some(value.clone()),
    };
    let none_wrap = Base58Wrap {
      req: value,
      opt: None,
    };

    let json_some = serde_json::to_string(&some_wrap).unwrap();
    assert_eq!(
      json_some,
      format!(r#"{{"req":"{expected}","opt":"{expected}"}}"#)
    );
    assert_eq!(
      serde_json::from_str::<Base58Wrap<T>>(&json_some).unwrap(),
      some_wrap
    );
    assert_eq!(
      serde_json::from_reader::<_, Base58Wrap<T>>(json_some.as_bytes()).unwrap(),
      some_wrap
    );
    let escaped = format!(
      r#"{{"req":{},"opt":{}}}"#,
      escape_json_str(expected),
      escape_json_str(expected)
    );
    assert_eq!(
      serde_json::from_str::<Base58Wrap<T>>(&escaped).unwrap(),
      some_wrap
    );
    let val = serde_json::to_value(&some_wrap).unwrap();
    assert_eq!(
      serde_json::from_value::<Base58Wrap<T>>(val).unwrap(),
      some_wrap
    );

    let json_none = serde_json::to_string(&none_wrap).unwrap();
    assert_eq!(json_none, format!(r#"{{"req":"{expected}","opt":null}}"#));
    assert_eq!(
      serde_json::from_str::<Base58Wrap<T>>(&json_none).unwrap(),
      none_wrap
    );
    assert_eq!(
      serde_json::from_str::<Base58Wrap<T>>(&format!(r#"{{"req":"{expected}"}}"#)).unwrap(),
      none_wrap
    );

    // Postcard writes the identical Base58 string (no `is_human_readable()` branching).
    let wire_some = postcard::to_stdvec(&some_wrap).unwrap();
    assert_eq!(
      wire_some,
      postcard::to_stdvec(&(expected, Some(expected))).unwrap()
    );
    assert_eq!(
      postcard::from_bytes::<Base58Wrap<T>>(&wire_some).unwrap(),
      some_wrap
    );
    let wire_none = postcard::to_stdvec(&none_wrap).unwrap();
    assert_eq!(
      postcard::from_bytes::<Base58Wrap<T>>(&wire_none).unwrap(),
      none_wrap
    );
  }

  #[test]
  fn base58_serde_widths_and_storages() {
    check_base58_helper(FixedBytes::<U0>::ZERO, "");
    check_base58_helper(FixedHash::<U0>::ZERO, "");
    check_base58_helper("0x01".parse::<FixedBytes<U1>>().unwrap(), "2");
    check_base58_helper("0x0fff".parse::<FixedBytes<U12>>().unwrap(), "2Dc");
    check_base58_helper("0x0fffff".parse::<H20>().unwrap(), "6Nht");
    check_base58_helper(b!("0x00000001" as B32), "1112");

    let pk: Pubkey = SOL_TOKEN_HEX.parse().unwrap();
    check_base58_helper(pk, SOL_TOKEN_B58);
    check_base58_helper(*pk.as_fixed_bytes(), SOL_TOKEN_B58);
    check_base58_helper(H256::ZERO, &"1".repeat(32));

    let sig: Signature = SOL_SIG_HEX.parse().unwrap();
    check_base58_helper(sig, SOL_SIG_B58);
    check_base58_helper(H512::ZERO, &"1".repeat(64));

    let eth_sig = EthSignature::repeat_byte(0xff);
    let eth_sig_b58 = format!("{}", eth_sig.fmt_base58());
    check_base58_helper(eth_sig, &eth_sig_b58);
    let _ = H520::from_base58_str(&eth_sig_b58).unwrap();

    // `B2048` / `Bloom` (256 bytes).
    let bloom = Bloom::repeat_byte(0x5a);
    let bloom_b58 = format!("{}", bloom.fmt_base58());
    check_base58_helper(bloom, &bloom_b58);
    let _ = B2048::from_base58_str(&bloom_b58).unwrap();

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::web3::BoxedBloom;

      let bbloom = BoxedBloom::repeat_byte(0x5a);
      check_base58_helper(bbloom, &bloom_b58);
    }
  }

  #[test]
  fn base58_untagged_enum_flatten_and_serde_test_tokens() {
    let pk: Pubkey = SOL_TOKEN_HEX.parse().unwrap();
    let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full", untagged)]
    enum KeyOrText {
      Key(#[serde(with = "karat::serde::base58::required")] Pubkey),
      Text(String),
    }

    assert_eq!(
      serde_json::from_str::<KeyOrText>(&format!("\"{SOL_TOKEN_B58}\"")).unwrap(),
      KeyOrText::Key(pk)
    );
    assert_eq!(
      serde_json::from_str::<KeyOrText>("\"0xdeadbeef\"").unwrap(),
      KeyOrText::Text(String::from("0xdeadbeef"))
    );

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full")]
    struct Inner {
      #[serde(with = "karat::serde::base58::optional")]
      key: Option<H160>,
    }

    #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
    #[serde(crate = "serde_full")]
    struct Outer {
      tag: u8,
      #[serde(flatten)]
      inner: Inner,
    }

    for opt in [Some(addr), None] {
      let outer = Outer {
        tag: 9,
        inner: Inner { key: opt },
      };
      let json = serde_json::to_string(&outer).unwrap();
      assert_eq!(serde_json::from_str::<Outer>(&json).unwrap(), outer);
    }

    // `serde_test` Readable & Compact tokens are identical.
    let single = SingleBase58(pk);
    let tokens = [
      Token::NewtypeStruct {
        name: "SingleBase58",
      },
      Token::Str(SOL_TOKEN_B58),
    ];
    assert_tokens(&single.readable(), &tokens);
    assert_tokens(&single.compact(), &tokens);
  }

  #[test]
  fn base58_negative_cases_and_redaction() {
    assert_de_tokens_error::<SingleBase58<B32>>(
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Str("1110"),
      ],
      "invalid character found in Base58 string",
    );
    assert_de_tokens_error::<SingleBase58<B32>>(
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Str("112"),
      ],
      "Base58 string does not match the width",
    );
    assert_de_tokens_error::<SingleBase58<H1>>(
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Str("3"),
      ],
      "Base58 string sets bits above the bit width",
    );
    assert_de_tokens_error::<SingleBase58<FixedBytes<U12>>>(
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Str("2Dd"),
      ],
      "Base58 string sets bits above the bit width",
    );

    // Non-string inputs receive exact fixed input-redacting message.
    for tokens in [
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Bool(true),
      ][..],
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::U64(987_654),
      ],
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Bytes(&[1, 2, 3, 4]),
      ],
      &[
        Token::NewtypeStruct {
          name: "SingleBase58",
        },
        Token::Unit,
      ],
    ] {
      assert_de_tokens_error::<Readable<SingleBase58<B32>>>(tokens, BASE58_EXPECTED);
      assert_de_tokens_error::<Compact<SingleBase58<B32>>>(tokens, BASE58_EXPECTED);
    }

    for bad_json in ["123456", "true", "null", "[1,2,3,4]", r#"{"a":1}"#] {
      let err = serde_json::from_str::<SingleBase58<B32>>(bad_json).unwrap_err();
      assert_eq!(err.to_string(), BASE58_EXPECTED, "{bad_json}");
      assert_eq!(err.classify(), Category::Data, "{bad_json}");
    }

    // Format errors pass through with original category.
    let eof = serde_json::from_str::<SingleBase58<B32>>("\"111").unwrap_err();
    assert_eq!(eof.classify(), Category::Eof);
    let io_err =
      serde_json::from_reader::<_, SingleBase58<B32>>(FailingReader(b"\"11")).unwrap_err();
    assert_eq!(io_err.classify(), Category::Io);
    assert_eq!(io_err.io_error_kind(), Some(io::ErrorKind::ConnectionReset));
  }
}
