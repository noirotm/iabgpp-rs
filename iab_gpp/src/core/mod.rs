use crate::core::base64::Base64Reader;
use crate::core::fibonacci::fibonacci_iterator;
use bitstream_io::{BigEndian, BitRead, BitReader, BitWrite, BitWriter};
use num_iter::range_inclusive;
use num_traits::{CheckedAdd, Num, NumAssignOps, ToPrimitive};
use std::collections::BTreeSet;
use std::io;
use std::io::{Cursor, Read, SeekFrom};
use std::iter::repeat_with;

mod base64;
mod fibonacci;

#[derive(Debug, Eq, PartialEq)]
pub struct GenericRange<X, Y> {
    pub key: X,
    pub range_type: Y,
    pub ids: BTreeSet<u16>,
}

pub type Range = GenericRange<u8, u8>;

pub trait DataRead {
    fn read_string(&mut self, chars: usize) -> io::Result<String>;

    fn read_datetime_as_unix_timestamp(&mut self) -> io::Result<u64>;

    fn read_fixed_bitfield(&mut self, bits: usize) -> io::Result<BTreeSet<u16>>;

    fn read_integer_range(&mut self) -> io::Result<Vec<u16>>;

    fn read_fibonacci_range<T>(&mut self) -> io::Result<BTreeSet<T>>
    where
        T: CheckedAdd + Copy + Num + NumAssignOps + Ord + PartialOrd + ToPrimitive;

    fn read_optimized_integer_range(&mut self) -> io::Result<BTreeSet<u16>>;

    /// Reads the publisher restrictions of a TCF EU v2 string: a 12-bit number of entries,
    /// each being a 6-bit key, a 2-bit type, and a fixed-integer range of IDs.
    ///
    /// The GPP specification describes the IDs of its `ArrayOfRanges` type as an
    /// `OptimizedIntRange`, but the TCF specification and the reference implementations
    /// use a bare range, without the max ID and Boolean.
    fn read_array_of_ranges(&mut self) -> io::Result<Vec<Range>>;
}

impl<T> DataRead for T
where
    T: BitRead,
{
    fn read_string(&mut self, chars: usize) -> io::Result<String> {
        repeat_with(|| self.read_unsigned::<6, u8>())
            .take(chars)
            .map(|r| r.map(|n| (n + 65) as char))
            .collect::<Result<String, _>>()
    }

    fn read_datetime_as_unix_timestamp(&mut self) -> io::Result<u64> {
        Ok(self.read_unsigned::<36, u64>()? / 10) // seconds
    }

    // todo: use u16 or generic as input type (spec doesn't restrict bitfield size, but output must be u16)
    fn read_fixed_bitfield(&mut self, bits: usize) -> io::Result<BTreeSet<u16>> {
        let mut result = BTreeSet::new();
        for i in 1..=bits {
            let b = self.read_bit()?;
            if b {
                result.insert(i as u16);
            }
        }

        Ok(result)
    }

    fn read_integer_range(&mut self) -> io::Result<Vec<u16>> {
        let n = self.read_unsigned::<12, u16>()?;
        let mut range = vec![];

        for _ in 0..n {
            let is_group = self.read_bit()?;
            if is_group {
                let start = self.read_unsigned::<16, u16>()?;
                let end = self.read_unsigned::<16, u16>()?;

                for id in start..=end {
                    range.push(id);
                }
            } else {
                let id = self.read_unsigned::<16, u16>()?;
                range.push(id);
            }
        }

        Ok(range)
    }

    fn read_fibonacci_range<N>(&mut self) -> io::Result<BTreeSet<N>>
    where
        N: CheckedAdd + Copy + Num + NumAssignOps + Ord + PartialOrd + ToPrimitive,
    {
        decode_fibonacci_range(self, false)
    }

    fn read_optimized_integer_range(&mut self) -> io::Result<BTreeSet<u16>> {
        let n = self.read_unsigned::<16, u16>()? as usize;
        let is_int_range = self.read_bit()?;
        if is_int_range {
            self.read_integer_range().map(|r| r.into_iter().collect())
        } else {
            self.read_fixed_bitfield(n)
        }
    }

    fn read_array_of_ranges(&mut self) -> io::Result<Vec<Range>> {
        let n = self.read_unsigned::<12, u16>()? as usize;
        repeat_with(|| {
            Ok(Range {
                // todo : impl FromBitStream for Range
                key: self.read_unsigned::<6, u8>()?,
                range_type: self.read_unsigned::<2, u8>()?,
                ids: self.read_integer_range()?.into_iter().collect(),
            })
        })
        .take(n)
        .collect()
    }
}

/// Reads a Fibonacci-coded integer.
///
/// When `canonical` is false, set bits beyond the largest Fibonacci number representable
/// by `N` are ignored. When it is true, they are reported as an overflow error.
fn decode_fibonacci_integer<R, N>(r: &mut R, canonical: bool) -> io::Result<N>
where
    R: BitRead + ?Sized,
    N: CheckedAdd + Copy + Num + NumAssignOps,
{
    let mut fib = fibonacci_iterator();
    let mut total = N::zero();
    let mut last_bit = false;

    loop {
        let bit = r.read_bit()?;

        // two consecutive 1's signal the end of the value
        if last_bit && bit {
            break;
        }

        match (bit, fib.next()) {
            (true, Some(v)) => total = total.checked_add(&v).ok_or_else(overflow_error)?,
            (true, None) if canonical => return Err(overflow_error()),
            _ => {}
        }
        last_bit = bit;
    }

    Ok(total)
}

/// Reads a Fibonacci range: a 12-bit number of entries, each being a Boolean group flag
/// followed by the Fibonacci-coded offset from the end of the previous entry, and for groups,
/// the Fibonacci-coded number of additional IDs.
///
/// When `canonical` is true, the range must be encoded as the reference implementations
/// encode it, i.e. consecutive IDs are always grouped together. As each Fibonacci integer
/// has a single encoding, this only requires every entry but the first to be at an offset
/// of at least 2 from the previous one, and every integer to fit in `N`.
fn decode_fibonacci_range<R, N>(r: &mut R, canonical: bool) -> io::Result<BTreeSet<N>>
where
    R: BitRead + ?Sized,
    N: CheckedAdd + Copy + Num + NumAssignOps + Ord + PartialOrd + ToPrimitive,
{
    let n = r.read_unsigned::<12, u16>()?;
    let mut range = BTreeSet::new();
    let mut last_id = N::zero();

    for i in 0..n {
        let is_group = r.read_bit()?;
        let offset: N = decode_fibonacci_integer(r, canonical)?;
        if canonical && i > 0 && offset == N::one() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "non-canonical Fibonacci range",
            ));
        }
        let start = last_id.checked_add(&offset).ok_or_else(overflow_error)?;

        if is_group {
            let count = decode_fibonacci_integer(r, canonical)?;
            let end = start.checked_add(&count).ok_or_else(overflow_error)?;
            for id in range_inclusive(start, end) {
                range.insert(id);
            }
            last_id = end;
        } else {
            range.insert(start);
            last_id = start;
        }
    }

    Ok(range)
}

fn overflow_error() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "integer overflow")
}

/// A seekable in-memory bit reader, used when decoding requires backtracking.
pub(crate) type SeekableBitReader = BitReader<Cursor<Vec<u8>>, BigEndian>;

/// Reads all the remaining bits of `r` into a seekable reader.
///
/// Reading stops at the end of the underlying data. Any trailing bits needed to complete
/// the last byte are set to zero, as is the case for padding in Base64-encoded segments.
pub(crate) fn read_remaining_bits<R: BitRead + ?Sized>(r: &mut R) -> io::Result<SeekableBitReader> {
    let mut w = BitWriter::endian(Vec::new(), BigEndian);
    loop {
        match r.read_bit() {
            Ok(bit) => w.write_bit(bit)?,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
    }
    w.byte_align()?;
    Ok(BitReader::endian(Cursor::new(w.into_writer()), BigEndian))
}

/// Returns the number of bits left to read.
pub(crate) fn remaining_bits(r: &mut SeekableBitReader) -> io::Result<u64> {
    let position = r.position_in_bits()?;
    let end = r.seek_bits(SeekFrom::End(0))?;
    r.seek_bits(SeekFrom::Start(position))?;
    Ok(end - position)
}

fn read_legacy_integer_range(r: &mut SeekableBitReader) -> io::Result<BTreeSet<u16>> {
    Ok(r.read_integer_range()?.into_iter().collect())
}

/// Reads a canonical Fibonacci range whose largest ID must be `max_id`.
///
/// Checking the max ID matters: a fixed-integer range holding a single ID is often a valid
/// canonical Fibonacci range of a single smaller ID, which leaves trailing bits unread.
fn read_canonical_fibonacci_range(
    r: &mut SeekableBitReader,
    max_id: u16,
) -> io::Result<BTreeSet<u16>> {
    check_max_id(decode_fibonacci_range(r, true)?, max_id)
}

fn check_max_id(ids: BTreeSet<u16>, max_id: u16) -> io::Result<BTreeSet<u16>> {
    if ids.last().copied().unwrap_or(0) != max_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "max ID does not match the largest ID",
        ));
    }
    Ok(ids)
}

/// Reads with `read`, and if that fails, reads again from the same position with `fallback`.
fn read_or_fallback<T>(
    r: &mut SeekableBitReader,
    read: impl FnOnce(&mut SeekableBitReader) -> io::Result<T>,
    fallback: impl FnOnce(&mut SeekableBitReader) -> io::Result<T>,
) -> io::Result<T> {
    let mark = r.position_in_bits()?;
    match read(r) {
        Ok(value) => Ok(value),
        Err(_) => {
            r.seek_bits(SeekFrom::Start(mark))?;
            fallback(r)
        }
    }
}

/// Reads a Fibonacci-coded OptimizedRange, as encoded by the reference implementations:
/// `Int(16)` max ID, followed by a Boolean, followed either by a Fibonacci range (true)
/// or a bitfield of max ID bits (false).
///
/// For backwards compatibility with strings produced by older reference implementations,
/// which encoded the range form as a fixed-integer range, the range is first decoded as
/// a canonical Fibonacci range whose largest ID is the max ID. If that fails, it is decoded
/// again as a fixed-integer range.
pub(crate) fn read_optimized_fibonacci_range(
    r: &mut SeekableBitReader,
) -> io::Result<BTreeSet<u16>> {
    let max_id = r.read_unsigned::<16, u16>()?;
    if !r.read_bit()? {
        return r.read_fixed_bitfield(max_id as usize);
    }
    read_or_fallback(
        r,
        |r| read_canonical_fibonacci_range(r, max_id),
        read_legacy_integer_range,
    )
}

/// Reads a Fibonacci-coded OptimizedRange, failing if it is not canonical: the range form
/// must be a canonical Fibonacci range, and the max ID must be the largest ID.
fn read_canonical_optimized_fibonacci_range(
    r: &mut SeekableBitReader,
) -> io::Result<BTreeSet<u16>> {
    let max_id = r.read_unsigned::<16, u16>()?;
    if r.read_bit()? {
        return read_canonical_fibonacci_range(r, max_id);
    }
    check_max_id(r.read_fixed_bitfield(max_id as usize)?, max_id)
}

/// Reads an N-ArrayOfRanges(X,Y) whose ranges are Fibonacci-coded OptimizedRanges.
///
/// Older reference implementations encoded the ranges as bare fixed-integer ranges, without
/// the max ID and Boolean. If any range of the array is not a canonical Fibonacci-coded
/// OptimizedRange, the whole array is read again using this legacy encoding.
pub(crate) fn read_array_of_optimized_fibonacci_ranges(
    r: &mut SeekableBitReader,
    key_bits: u32,
    type_bits: u32,
) -> io::Result<Vec<Range>> {
    type IdsReader = fn(&mut SeekableBitReader) -> io::Result<BTreeSet<u16>>;
    let read_entries = |read_ids: IdsReader| {
        move |r: &mut SeekableBitReader| -> io::Result<Vec<Range>> {
            let n = r.read_unsigned::<12, u16>()? as usize;
            repeat_with(|| {
                Ok(Range {
                    key: r.read_unsigned_var(key_bits)?,
                    range_type: r.read_unsigned_var(type_bits)?,
                    ids: read_ids(r)?,
                })
            })
            .take(n)
            .collect()
        }
    };

    read_or_fallback(
        r,
        read_entries(read_canonical_optimized_fibonacci_range),
        read_entries(read_legacy_integer_range),
    )
}

pub(crate) fn base64_bit_reader<R: Read>(r: R) -> BitReader<impl Read, BigEndian> {
    let base64_reader = Base64Reader::new(r);
    BitReader::endian(base64_reader, BigEndian)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use test_case::test_case;

    /// Transform a string of literal binary digits into a vector of bytes.
    /// Zeroes will be appended to fill missing bits.
    fn b(s: &str) -> Vec<u8> {
        let chars = s
            .chars()
            .filter(|&c| c == '1' || c == '0')
            .collect::<Vec<_>>();
        chars
            .chunks(8)
            .map(|c| (8 - c.len(), String::from_iter(c)))
            .map(|(l, s)| u8::from_str_radix(&s, 2).map(|n| n << l))
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or(vec![])
    }

    fn r<R: Read>(r: R) -> BitReader<impl Read, BigEndian> {
        BitReader::endian(r, BigEndian)
    }

    #[test_case("00000001 00000010 00000011" => vec![1, 2, 3])]
    #[test_case("000000 010000 001000 000011" => vec![1, 2, 3])]
    #[test_case("000000 010000 001000 000011 1000" => vec![1, 2, 3, 128])]
    #[test_case("000000 010000 001000 000011 100" => vec![1, 2, 3, 128])]
    #[test_case("000000 010000 001000 000011 1001" => vec![1, 2, 3, 144])]
    fn bytes(s: &str) -> Vec<u8> {
        b(s)
    }

    #[test_case("11" => 1)]
    #[test_case("011" => 2)]
    #[test_case("0011" => 3)]
    #[test_case("1011" => 4)]
    #[test_case("00011" => 5)]
    #[test_case("10011" => 6)]
    #[test_case("01011" => 7)]
    #[test_case("0100000000001011" => 2 ; "overflow for u8")] // ignore bits we can't encode
    fn read_fibonacci(s: &str) -> u8 {
        decode_fibonacci_integer(&mut r(Cursor::new(b(s))), false).unwrap()
    }

    #[test]
    fn read_canonical_fibonacci_rejects_overflow() {
        assert!(
            decode_fibonacci_integer::<_, u8>(&mut r(Cursor::new(b("0100000000001011"))), true)
                .is_err()
        );
    }

    #[test_case("000000000010 0 0011 1 011 0011" => true ; "canonical")]
    #[test_case("000000000010 0 0011 0 11" => false ; "consecutive single entries")]
    #[test_case("000000000010 1 011 011 1 11 11" => false ; "consecutive groups")]
    #[test_case("000000000001 0 11" => true ; "first entry at offset 1")]
    fn is_canonical_fibonacci_range(s: &str) -> bool {
        decode_fibonacci_range::<_, u16>(&mut r(Cursor::new(b(s))), true).is_ok()
    }

    #[test_case("101010", 1 => "k")]
    #[test_case("101010 101011", 2 => "kl")]
    fn read_string(s: &str, chars: usize) -> String {
        r(Cursor::new(b(s))).read_string(chars).unwrap()
    }

    #[test_case("001111101100100110001110010001011101" => 1685434479)]
    #[test_case("000000000000000000000000000000000000" => 0)]
    fn read_datetime_as_unix_timestamp(s: &str) -> u64 {
        r(Cursor::new(b(s)))
            .read_datetime_as_unix_timestamp()
            .unwrap()
    }

    #[test_case("10101", 5 => BTreeSet::from_iter([1, 3, 5]))]
    #[test_case("101010", 6 => BTreeSet::from_iter([1, 3, 5]))]
    #[test_case("101010", 0 => BTreeSet::from_iter([]))]
    fn read_fixed_bitfield(s: &str, bits: usize) -> BTreeSet<u16> {
        r(Cursor::new(b(s))).read_fixed_bitfield(bits).unwrap()
    }

    #[test_case("000000000010 0 0000000000000011 1 0000000000000101 0000000000001000" => vec![3, 5, 6, 7, 8] ; "test1")]
    fn read_integer_range(s: &str) -> Vec<u16> {
        r(Cursor::new(b(s))).read_integer_range().unwrap()
    }

    #[test_case("000000000000" => Vec::<u8>::new() ; "empty")]
    #[test_case("000000000001 0 0011" => vec![3] ; "single non-group")]
    #[test_case("000000000001 1 0011 011" => vec![3, 4, 5] ; "single group")]
    #[test_case("000000000010 0 0011 1 011 0011" => vec![3, 5, 6, 7, 8] ; "non-group then group")]
    #[test_case("000000000010 0 011 0 1011" => vec![2, 6] ; "two non-group")]
    #[test_case("000000000011 0 011 0 1011 0 1011" => vec![2, 6, 10] ; "three non-group with larger deltas")]
    #[test_case("000000000100 0 11 0 11 0 11 0 11" => vec![1, 2, 3, 4] ; "four consecutive non-group unit deltas")]
    #[test_case("000000000010 1 011 0011 0 1011" => vec![2, 3, 4, 5, 9] ; "group then non-group")]
    fn read_fibonacci_range(s: &str) -> Vec<u8> {
        r(Cursor::new(b(s)))
            .read_fibonacci_range()
            .unwrap()
            .iter()
            .cloned()
            .collect()
    }

    #[test_case("0000000000000000 1 000000000010 0 0000000000000011 1 0000000000000101 0000000000001000" => BTreeSet::from_iter([3, 5, 6, 7, 8]) ; "test1")]
    #[test_case("0000000000000101 0 10101" => BTreeSet::from_iter([1, 3, 5]) ; "test2")]
    fn read_optimized_int_range(s: &str) -> BTreeSet<u16> {
        r(Cursor::new(b(s))).read_optimized_integer_range().unwrap()
    }

    #[test_case("000000000000" => Vec::<Range>::new() ; "empty")]
    #[test_case("000000000001 000011 01 000000000011 0 0000000000000001 0 0000000000000011 0 0000000000000101" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::from_iter([1, 3, 5]),
        },
    ] ; "1 element")]
    #[test_case("000000000010 000011 01 000000000011 0 0000000000000001 0 0000000000000011 0 0000000000000101 000010 10 000000000010 0 0000000000000011 1 0000000000000101 0000000000001000" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::from_iter([1, 3, 5]),
        },
        Range {
            key: 2,
            range_type: 2,
            ids: BTreeSet::from_iter([3, 5, 6, 7, 8]),
        },
    ] ; "2 elements")]
    fn read_array_of_ranges(s: &str) -> Vec<Range> {
        r(Cursor::new(b(s))).read_array_of_ranges().unwrap()
    }

    fn seekable(s: &str) -> SeekableBitReader {
        read_remaining_bits(&mut r(Cursor::new(b(s)))).unwrap()
    }

    #[test_case("0000000000001000 1 000000000010 0 0011 1 011 0011" => BTreeSet::from_iter([3, 5, 6, 7, 8]) ; "fibonacci range")]
    #[test_case("0000000000000100 1 000000000001 1 11 0011" => BTreeSet::from_iter([1, 2, 3, 4]) ; "fibonacci single group")]
    #[test_case("0000000000000101 0 10101" => BTreeSet::from_iter([1, 3, 5]) ; "bitfield")]
    #[test_case("0000000000001000 1 000000000010 0 0000000000000011 1 0000000000000101 0000000000001000" => BTreeSet::from_iter([3, 5, 6, 7, 8]) ; "legacy fixed integer range")]
    #[test_case("0000000000000000 1 000000000000" => BTreeSet::new() ; "empty range")]
    #[test_case("0000001001001111 1 000000000001 0 0000001001001111" => BTreeSet::from_iter([591]) ; "legacy single id also valid as fibonacci")]
    fn read_optimized_fibonacci_range(s: &str) -> BTreeSet<u16> {
        super::read_optimized_fibonacci_range(&mut seekable(s)).unwrap()
    }

    #[test]
    fn read_optimized_fibonacci_range_rejects_non_canonical_and_invalid_legacy() {
        // 3 and 4 encoded as two single entries instead of one group: not canonical,
        // and not a valid legacy range either
        assert!(
            super::read_optimized_fibonacci_range(&mut seekable(
                "0000000000000100 1 000000000010 0 0011 0 11"
            ))
            .is_err()
        );
    }

    #[test_case("000000000000" => Vec::<Range>::new() ; "empty")]
    #[test_case("000000000001 000011 01 0000000000000101 0 10101" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::from_iter([1, 3, 5]),
        },
    ] ; "bitfield")]
    #[test_case("000000000010 000011 01 0000000000000101 0 10101 000010 10 0000000000101000 1 000000000010 1 0011 0011 0 000000011" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::from_iter([1, 3, 5]),
        },
        Range {
            key: 2,
            range_type: 2,
            ids: BTreeSet::from_iter([3, 4, 5, 6, 40]),
        },
    ] ; "bitfield and fibonacci range")]
    #[test_case("000000000001 000011 01 000000000010 0 0000000000000011 1 0000000000000101 0000000000001000" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::from_iter([3, 5, 6, 7, 8]),
        },
    ] ; "legacy fixed integer range")]
    #[test_case("000000000001 000011 01 0000000000000000 1 000000000000" => vec![
        Range {
            key: 3,
            range_type: 1,
            ids: BTreeSet::new(),
        },
    ] ; "empty fibonacci range")]
    fn read_array_of_optimized_fibonacci_ranges(s: &str) -> Vec<Range> {
        super::read_array_of_optimized_fibonacci_ranges(&mut seekable(s), 6, 2).unwrap()
    }
}
