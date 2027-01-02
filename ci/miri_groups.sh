#!/bin/bash
set -eo pipefail

# One row per test source: shard, feature set, module, and optional test names within it.
# @ starts an integration binary. A file owns its inline and macro-generated modules, but no
# other file below it. The names after a module are exact libtest filters. --parts shows the
# library build that owns each row, including rows that run only in native CI.
#
# The common tests run on every target. The other feature sets run on x86-64 Linux under both
# borrow models. Each shard has a six-hour budget. Moving a row changes no other row's filters.
miri_groups=(
  "1 common integer::arithmetic::tests"
  "6 common integer::arithmetic::tests::bits"
  "3 common integer::arithmetic::tests::bytes"
  "3 common integer::arithmetic::tests::casts"
  "10 common integer::arithmetic::tests::compare"
  "8 common integer::arithmetic::tests::digits"
  "1 common integer::arithmetic::tests::division"
  "2 common integer::arithmetic::tests::fields"
  "4 common integer::arithmetic::tests::fixed_bits"
  "7 common integer::arithmetic::tests::floats"
  "4 common integer::arithmetic::tests::gcd"
  "6 common integer::arithmetic::tests::heap"
  "3 common integer::arithmetic::tests::kernels"
  "5 common integer::arithmetic::tests::limbs"
  "2 common integer::arithmetic::tests::literal"
  "5 common integer::arithmetic::tests::mixed"
  "7 common integer::arithmetic::tests::modular"
  "8 common integer::arithmetic::tests::modular_int"
  "10 common integer::arithmetic::tests::montgomery"
  "4 common integer::arithmetic::tests::native_nonzero"
  "6 common integer::arithmetic::tests::natives"
  "10 common integer::arithmetic::tests::nonzero"
  "9 common integer::arithmetic::tests::nonzero_casts"
  "1 common integer::arithmetic::tests::powers"
  "7 common integer::arithmetic::tests::serde"
  "3 common integer::arithmetic::tests::serde_helpers"
  "9 common integer::arithmetic::tests::shared"
  "6 common integer::arithmetic::tests::shifts"
  "5 common integer::arithmetic::tests::text"
  "9 common integer::arithmetic::tests::views"
  "2 common integer::arithmetic::tests::wide"
  "8 common integer::arithmetic::tests::wrappers"
  "10 common integer::monty::tests"
  "2 common integer::tests"
  "3 common integer::traits::tests"

  # limb_layer_tests! expands in these signed and unsigned instances.
  "3 common int::half_limbs::tests"
  "5 common int::input::tests"
  "7 common int::signed::b8::tests"
  "9 common int::signed::b16::tests"
  "10 common int::signed::b32::tests"
  "9 common int::signed::b64::tests"
  "10 common int::signed::b128::tests"
  "6 common int::unsigned::b8::tests"
  "6 common int::unsigned::b16::tests"
  "7 common int::unsigned::b32::tests"
  "5 common int::unsigned::b64::tests"
  "8 common int::unsigned::b128::tests"
  "4 common int::tests"
  "4 common int::work::tests"

  "3 common decimal::tests"
  "1 common decimal::tests::digits"
  "1 common decimal::dynamic::digits::tests"
  "1 common decimal::dynamic::grow::order::tests"
  "1 common decimal::dynamic::grow::words::tests"
  "2 common decimal::tests::floats"
  "6 common decimal::tests::floats_bridge"
  "7 common decimal::tests::heap"
  "4 common decimal::tests::literal"
  "5 common decimal::tests::operators"
  "8 common decimal::tests::read"
  "9 common decimal::tests::rounded"
  "10 common decimal::scaled::tests"
  "4 common decimal::traits::tests"

  "1 common float::tests::arithmetic"
  "2 common float::tests::bits"
  "2 common float::tests::bridge"
  "3 common float::tests::classes"
  "4 common float::tests::constants"
  "3 common float::tests::convert"
  "5 common float::tests::digits"
  "4 common float::tests::division"
  "6 common float::tests::exact"
  "5 common float::tests::exceptions"
  "7 common float::tests::formats"
  "6 common float::tests::fused"
  "8 common float::tests::generic"
  "7 common float::tests::integers"
  "8 common float::tests::integral"
  "9 common float::tests::order"
  "9 common float::tests::parse"
  "10 common float::tests::power"
  "1 common float::tests::precision"
  "2 common float::tests::rounding"
  "10 common float::tests::serde"
  "8 common float::tests::shortest"
  "3 common float::tests::sign"
  "5 common float::tests::slice"
  "4 common float::tests::text"
  "6 common float::tests::traits"
  "7 common float::tests::views"
  "9 common float::tests::widen"

  "1 common atomic::tests::basics"
  "2 common atomic::tests::bits"
  "3 common atomic::tests::casts"
  "4 common atomic::tests::decimals"
  "5 common atomic::tests::floats"
  "6 common atomic::tests::integers"
  "7 common atomic::tests::serde"
  "8 common atomic::tests::threads"
  "9 common atomic::tests::wide"
  # --cfg loom replaces the atomic cells and requires loom's own scheduler in ci.yml.
  "- native atomic::tests::interleavings"
  "- native atomic::tests::interleavings::flags"
  "- native atomic::tests::interleavings::floats"

  "1 common db::tests"
  "5 common db::tests::coefficient"
  "8 common db::tests::ordered"
  "10 common db::tests::text"
  # Only driver codecs here. The connection tests call C or need servers in databases.yml.
  "1 db db::pg_wire::tests"
  "1 db db::sqlx::postgres::tests"
  "1 db db::tests::diesel_mysql"
  "1 db db::tests::diesel_postgres"
  "1 db db::tests::number"
  "1 db @dynamic_pg"
  "1 db @postgres_types decimal_exact_wire_vectors heap_storages_postgres_types triomphe_storages_postgres_types"

  "2 common aliases::tests"
  "3 common bytes::repr::tests"
  "3 common bytes::tests"
  "4 common hash::tests"
  "5 common layout::tests"
  "6 common rounding::tests"
  "7 common serde::tests"
  "8 common width::array_size::tests"
  "9 common width::tests"
  # The host codec needs no Python interpreter. The full u16 and float sweeps run natively.
  "6 common python::tests decimal_integer_bound decimal_spellings bounded_output hash_spelling"

  "2 common @allocations"
  "7 common @assign"
  "4 common @bytemuck"
  "6 common @bytes_results"
  "5 common @bytes_serde"
  "1 common @dynamic_pair"
  "2 common @dynamic_heap"
  "3 common @dynamic_parse"
  "4 common @dynamic_format"
  "5 common @dynamic_order"
  "6 common @dynamic_round"
  "7 common @dynamic_add"
  "8 common @dynamic_product"
  "9 common @dynamic_division"
  "10 common @dynamic_ticks"
  "1 common @dynamic_words"
  "2 common @dynamic_ops"
  "3 common @dynamic_fixed"
  "4 common @dynamic_integer"
  "5 common @dynamic_float_in"
  "6 common @dynamic_float_out"
  "7 common @dynamic_growable_pair"
  "8 common @dynamic_growable_text"
  "9 common @dynamic_growable_linear"
  "10 common @dynamic_growable_products"
  "1 common @dynamic_growable_division"
  "2 common @dynamic_growable_ticks"
  "3 common @dynamic_growable_convert"
  "4 common @dynamic_growable_api"
  "9 common @folds"
  "4 common @gcd"
  "4 common @modular"
  "6 common @glob_import"
  "9 common @late_results"
  "9 common @linear"
  "10 common @monty"
  # Leave the exhaustive byte substitutions and megabyte inputs to the native suite.
  "5 common @number_texts error_kind_predicates_and_display every_rule_and_index_across_types_and_storages bounds_for_all_thirteen_widths writing_matches_format_and_serde decimal_coefficients_all_storages_and_scaled non_default_limb_and_nonzero_round_trips"
  # A single proptest binary with a suite per decimal layout. Spread its expanded tests
  # over the shards so the 64-bit jobs do not spend a whole job on the oracle alone.
  "split common @oracle"
  "6 common @readers"
  "6 common @products"
  "2 common @rounded"
  "8 common @sources"
  "7 common @zerocopy"
  "8 common @zeroize"
  # The stable compiler supplies trybuild's stderr snapshots. GraphQL 7.2.1 fails to compile
  # on this nightly (rust-lang/rust#100013), and pest's stack probe needs exposed provenance.
  "- native @ui"
  "- native @async_graphql"

  # These generators and codecs sweep thousands of draws or every encoding even under Miri.
  # Exercise their storage, shrink trees and wire formats here. Stable runs the sweeps.
  "3 extra arbitrary::tests fixed_bytes_and_hash_heap_arbitrary"
  "3 extra arbitrary::integer::tests integer_heap_arbitrary"
  "3 extra arbitrary::dynamic::tests dynamic_arbitrary_empty_and_size_hint"
  "3 extra float::tests::sample alternate_storages_draw_identical_bits arbitrary_tests::arbitrary_f128_short_data_prefixes"
  "3 extra proptest::tests fixed_bytes_and_hash_heap_proptest"
  "3 extra proptest::integer::tests integer_heap_proptest"
  "3 extra proptest::dynamic::tests dynamic_proptest_shrink_to_three_sig_digits"
  "3 extra quickcheck::tests fixed_bytes_and_hash_heap_quickcheck"
  "3 extra quickcheck::integer::tests integer_heap_quickcheck"
  "3 extra quickcheck::dynamic::tests dynamic_quickcheck_shrink_invariants"
  "3 extra sample::tests chain_examples bytes_scripted_edge_paths"
  "3 extra sample::integer::tests nonzero_one_bit_signed_is_always_minus_one_and_never_zero"
  "3 extra sample::dynamic::tests dynamic_shrink_chain_exact_sequence"
  "3 extra rand::float::tests"
  "3 extra @alloy_primitives"
  "3 extra @borsh heap_storages_borsh triomphe_storages_borsh sequential_stream_decoding"
  "3 extra @borsh::dynamic dynamic_fixed_golden_bytes dynamic_fixed_refusals dynamic_heap_and_growable_round_trips dynamic_growable_golden_bytes dynamic_growable_refusals"
  "3 extra @borsh::floats bytes_and_errors"
  "3 extra @rand heap_storages_rand"
  "3 extra @rand::dynamic dynamic_single_value_and_errors dynamic_full_spans_and_wide_storages dynamic_cross_storage_determinism dynamic_heap_and_growable_ranges"
  "3 extra @rand::floats one_seed_gives_these_samples"
  "3 extra @schemars heap_storages_schemars triomphe_storages_schemars"
  "3 extra @schemars::dynamic dynamic_decimal_schemas dynamic_heap_and_growable_schemas"
  "3 extra @schemars::floats schemas_of_floats"
  "3 extra @web3_codecs eip55_codec::eip55_all_storages base58_codec::wide_widths_and_all_storages"

  # The native suites enumerate encodings and long prefixes. Exercise borrowed and owned
  # results, unaligned data, failed reads and buffer limits without those sweeps.
  "4 codecs archive::tests"
  "4 codecs archive::tests::patterns arbitrary_bytes decimal_limits"
  "4 codecs archive::tests::storage"
  "4 codecs @rkyv"
  "4 codecs @dynamic_rust_decimal"
  "4 codecs @dynamic_bigdecimal"
  "4 codecs ndarray::tests"
  "4 codecs num_bigint::tests mixed_limbs_and_long_runs nonzero_owned_and_borrowed"
  "4 codecs rlp::tests header_errors_and_cursor storages_agree"
  "4 codecs scale::tests memory_limits failed_heap_reads_obey_input_hooks borsh_layout"
  "4 codecs scale::tests::bounds"
  "4 codecs scale::tests::dynamic fixed_round_trips_and_golden_bytes heap_and_growable_round_trips growable_refusals_and_memory_tracking dynamic_borsh_agreement"
  "4 codecs subtle::tests array_limbs heap_comparisons"
  "4 codecs wasm::tests"
  "4 codecs wasm::tests::base58 solana_vectors invalid_text_and_value"
  "4 codecs wasm::tests::floats extended_bits"
  "4 codecs wasm::tests::integers invalid_integer_digits wide_values"
  "4 codecs wasm::tests::text"

  # Miri thins the fixed and variable precision kernels and the individual rows. The stream
  # checks return immediately there. Exercise retries up to 80 limbs and the two-result paths.
  "2 maths maths::tests a_fixed_precision_is_the_capacity"
  "2 maths decimal::maths::tests evaluations_repeat_until_one_decides an_interval_decides_a_rounding"
  "2 maths float::tests::maths::algebraic hard_operands_reach_the_longer_evaluations"
  "2 maths float::tests::maths::circular rows pairs_are_their_halves"
  "2 maths float::tests::maths::exponential rows"
  "2 maths float::tests::maths::hyperbolic rows"
  "2 maths float::tests::maths::inverse rows"
  "2 maths float::tests::maths::logarithm rows"
  "2 maths float::tests::maths::numbers quotients_and_roots_of_few_limbs"
  "2 maths float::tests::maths::power rows"
  "2 maths float::tests::maths::status cubes_at_the_ends"
  "2 maths @decimal_maths scaled_unsigned_and_trait_dispatch heap_storages_maths triomphe_storage_maths"
  "2 maths @behaviour_decimals predicates::is_one_across_scales_fixed_and_inline add_sub::multi_word_subtraction_borrow_and_sign_flip div::exact_halving_minimal_extra_scale rounding::round_dp_down_truncates_long_tails_toward_zero"
  "2 maths @dynamic_features"
  "2 maths @num_traits rounded_powers heap_storages_num_traits"
  "2 maths @num_traits::floats wide_formats_into_the_natives"
  "2 maths @num_traits::functions powers_are_those_of_the_format"
  # The method matrix repeats every operation in every mode on 64 pairs per storage without a
  # Miri tier. The native reference needs platform libm. The TSV sweep alone makes 3,872 calls.
  "- native float::tests::maths::methods"
  "- native float::tests::maths::native"
  "- native @decimal_maths::golden"
)

# Built from the files of src/ that hold unsafe outside of tests (the non-zero, cast, native,
# view, float-slice, heap-layout, bytemuck, zerocopy and atomic modules) and the test modules
# that call them. Each name must be a row of miri_groups above.
miri_unsafe_groups=(
  "1 integer::arithmetic::tests::casts"
  "1 integer::arithmetic::tests::native_nonzero"
  "1 integer::arithmetic::tests::natives"
  "2 integer::arithmetic::tests::nonzero"
  "2 integer::arithmetic::tests::nonzero_casts"
  "3 integer::arithmetic::tests::views"
  "3 float::tests::views"
  "3 float::tests::slice"
  "3 layout::tests"
  "4 integer::arithmetic::tests::heap"
  "4 decimal::tests::heap"
  "4 @dynamic_heap"
  "5 atomic::tests::basics"
  "5 atomic::tests::bits"
  "5 atomic::tests::casts"
  "5 atomic::tests::decimals"
  "5 atomic::tests::floats"
  "6 atomic::tests::integers"
  "6 atomic::tests::serde"
  "6 atomic::tests::threads"
  "6 atomic::tests::wide"
  "6 @bytemuck"
  "6 @zerocopy"
)

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cd "$here/.."

miri_plan() {
  {
    printf '%s\n' "${miri_groups[@]}"
    printf '%s\n' "---"
    printf '%s\n' "${miri_unsafe_groups[@]}"
  } | python3 ci/miri_groups.py "$@"
}

if [ "$#" -eq 1 ] && { [ "$1" = --check ] || [ "$1" = --check-unsafe ] || [ "$1" = --parts ]; }; then
  miri_plan "$1"
  exit
fi
if [ "$#" -eq 2 ] && [ "$1" = --compare ]; then
  miri_plan "$@"
  exit
fi
if [ "$#" -ne 4 ] || [ -z "$1" ] || { [ "$3" != all_tests ] && [ "$3" != unsafe ]; }; then
  echo "usage: $0 --check | --check-unsafe | --parts | --compare <dir> | <target> <tb|sb> <all_tests|unsafe> <shard>" >&2
  exit 2
fi
if [ "$3" = unsafe ]; then
  miri_plan --check-unsafe "$4"
else
  miri_plan --check "$4"
fi
source "$here/miri_env.sh"
miri_setup "$1" "$2"
export RUSTFLAGS='--cfg all_tests'
if [ "$3" = unsafe ]; then
  miri_plan --unsafe "$1" "$4"
else
  miri_plan "$1" "$4"
fi
