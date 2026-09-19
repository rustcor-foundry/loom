use super::has_reserved_bit7_in_glyph_flags;

const CLEAN_FONT: &[u8] =
    include_bytes!("../../../../../app/assets/bundled/fonts/roboto/Roboto-Regular.ttf");

fn first_simple_glyph_flag_offset(data: &[u8], face_index: u32) -> Option<usize> {
    let face = owned_ttf_parser::Face::parse(data, face_index).ok()?;
    let glyf = face
        .raw_face()
        .table(owned_ttf_parser::Tag::from_bytes(b"glyf"))?;
    let loca = face
        .raw_face()
        .table(owned_ttf_parser::Tag::from_bytes(b"loca"))?;
    let head = face
        .raw_face()
        .table(owned_ttf_parser::Tag::from_bytes(b"head"))?;
    let glyf_start = glyf.as_ptr() as usize - data.as_ptr() as usize;
    let long_locations = u16::from_be_bytes([head[50], head[51]]) == 1;

    let read_location = |index: usize| -> Option<usize> {
        if long_locations {
            let offset = index.checked_mul(4)?;
            Some(u32::from_be_bytes(loca.get(offset..offset + 4)?.try_into().ok()?) as usize)
        } else {
            let offset = index.checked_mul(2)?;
            Some(u16::from_be_bytes(loca.get(offset..offset + 2)?.try_into().ok()?) as usize * 2)
        }
    };

    for glyph_index in 0..face.number_of_glyphs() as usize {
        let offset = read_location(glyph_index)?;
        let next_offset = read_location(glyph_index + 1)?;
        let number_of_contours = i16::from_be_bytes(glyf.get(offset..offset + 2)?.try_into().ok()?);
        if number_of_contours <= 0 {
            continue;
        }

        let end_points_end = offset.checked_add(10 + number_of_contours as usize * 2)?;
        if end_points_end > next_offset {
            continue;
        }
        let instruction_length = u16::from_be_bytes(
            glyf.get(end_points_end..end_points_end + 2)?
                .try_into()
                .ok()?,
        ) as usize;
        let flags_start = end_points_end.checked_add(2 + instruction_length)?;
        if flags_start < next_offset {
            return Some(glyf_start + flags_start);
        }
    }
    None
}

#[test]
fn bundled_font_has_no_reserved_simple_glyph_flags() {
    assert!(!has_reserved_bit7_in_glyph_flags(CLEAN_FONT, 0));
}

#[test]
fn rejects_reserved_bit_on_simple_glyph_flag() {
    let mut corrupted = CLEAN_FONT.to_vec();
    let flag_offset = first_simple_glyph_flag_offset(&corrupted, 0)
        .expect("bundled fixture should contain a simple glyph");
    corrupted[flag_offset] |= 0x80;

    assert!(has_reserved_bit7_in_glyph_flags(&corrupted, 0));
}
