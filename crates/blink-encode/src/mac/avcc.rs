//! Length-prefixed AVCC (`VideoToolbox` output) to Annex B conversion.
//!
//! Writes into a caller-owned reusable buffer so steady-state encoding never
//! allocates.

const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// Appends `avcc` NAL units (each prefixed with a big-endian `u32` length) as
/// Annex B access units into `out`.
///
/// When `include_parameter_sets` is true (on IDR frames), `sps` and `pps` are
/// written ahead of the slice data with four-byte start codes.
pub(super) fn append_avcc_as_annexb(
    out: &mut Vec<u8>,
    avcc: &[u8],
    sps: Option<&[u8]>,
    pps: Option<&[u8]>,
    include_parameter_sets: bool,
) -> bool {
    out.clear();
    if include_parameter_sets {
        if let Some(sps) = sps {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(sps);
        }
        if let Some(pps) = pps {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(pps);
        }
    }
    let mut rest = avcc;
    while !rest.is_empty() {
        let Some((len_bytes, tail)) = rest.split_at_checked(4) else {
            return false;
        };
        let Ok(raw_len) = <[u8; 4]>::try_from(len_bytes) else {
            return false;
        };
        let Ok(nal_len) = usize::try_from(u32::from_be_bytes(raw_len)) else {
            return false;
        };
        let Some((nal, next)) = tail.split_at_checked(nal_len) else {
            return false;
        };
        if !nal.is_empty() {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(nal);
        }
        rest = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_multiple_nals_and_prepends_parameter_sets_on_idr() {
        let sps = [0x67, 0x64, 0x00, 0x28];
        let pps = [0x68, 0xee, 0x3c, 0xb0];
        let avcc = [0, 0, 0, 3, 0x65, 0x88, 0x84, 0, 0, 0, 2, 0x41, 0x9a];
        let mut out = Vec::new();
        assert!(append_avcc_as_annexb(
            &mut out,
            &avcc,
            Some(&sps),
            Some(&pps),
            true
        ));
        assert_eq!(
            out,
            [
                0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, 0, 0, 0, 1, 0x68, 0xee, 0x3c, 0xb0, 0, 0, 0, 1,
                0x65, 0x88, 0x84, 0, 0, 0, 1, 0x41, 0x9a
            ]
        );
    }

    #[test]
    fn rejects_truncated_length_or_payload() {
        let mut out = Vec::new();
        assert!(!append_avcc_as_annexb(
            &mut out,
            &[0, 0, 1],
            None,
            None,
            false
        ));
        assert!(!append_avcc_as_annexb(
            &mut out,
            &[0, 0, 0, 5, 0x41, 0x9a],
            None,
            None,
            false
        ));
    }
}
