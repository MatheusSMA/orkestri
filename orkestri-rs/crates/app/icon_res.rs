// Included by the build scripts of the app and of the setup: one .ico as a compiled resource file (.res) the linker takes
// beside the manifest, so the executable carries the icon (RT_ICON 1..n, RT_GROUP_ICON 1) with no resource compiler.
fn icon_res(ico: &[u8]) -> Vec<u8> {
    let u32_at = |i: usize| u32::from_le_bytes(ico[i..i + 4].try_into().unwrap()) as usize;
    // One entry: 32-byte header (sizes, ordinal type and name, flags, neutral language), then the data on 4 bytes.
    let entry = |out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]| {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for v in [0xffff, kind, 0xffff, id, 0, 0, flags, 0] {
            out.extend(u16::to_le_bytes(v));
        }
        out.extend([0; 8]);
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    };
    let mut out = vec![];
    entry(&mut out, 0, 0, 0, &[]); // the empty entry every .res starts with
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = vec![0, 0, 1, 0];
    group.extend(count.to_le_bytes());
    for i in 0..count {
        let e = 6 + 16 * i as usize; // ICONDIRENTRY; the group entry is its first 12 bytes and the image's id
        entry(&mut out, 3, i + 1, 0x1010, &ico[u32_at(e + 12)..][..u32_at(e + 8)]);
        group.extend(&ico[e..e + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    entry(&mut out, 14, 1, 0x1030, &group);
    out
}
