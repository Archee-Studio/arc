use crate::mid::air::{FORMAT_MAJOR, FORMAT_MINOR, FORMAT_PATCH, SectionCodec, parse_directory};

use crate::back::emit::error::EmitError;
use crate::back::emit::format::push_json_escaped;
use crate::back::emit::registry::ViewEmitter;
use crate::back::emit::types::{Artifact, EmitInput, ViewKind};

#[derive(Clone, Copy, Debug, Default)]
pub struct IrEmitter;

impl IrEmitter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

fn codec_name(codec: SectionCodec) -> &'static str {
    match codec {
        SectionCodec::Raw => "raw",
        SectionCodec::Zstd => "zstd",
    }
}

fn render_ir_summary_json(input: &EmitInput<'_>) -> Result<String, EmitError> {
    let header = input.linked.packet.header;
    let sections = parse_directory(&input.linked.packet.bytes, &header)?;
    let m = &input.linked.metrics;

    let mut out = String::with_capacity(1024);
    out.push_str("{\n");
    out.push_str("  \"schema\": \"arc.ir.summary.0.1.0\",\n");
    out.push_str("  \"design\": ");
    push_json_escaped(&mut out, input.design_name);
    out.push_str(",\n");
    out.push_str(&format!(
        "  \"format_version\": \"{FORMAT_MAJOR}.{FORMAT_MINOR}.{FORMAT_PATCH}\",\n"
    ));
    out.push_str(&format!("  \"phase\": \"{:?}\",\n", header.phase));
    out.push_str(&format!("  \"flags\": {},\n", header.flags));
    out.push_str(&format!(
        "  \"byte_len\": {},\n",
        input.linked.packet.bytes.len()
    ));
    out.push_str(&format!("  \"seal_id\": \"{}\",\n", header.seal_id));
    out.push_str(&format!("  \"body_id\": \"{}\",\n", header.body_id));
    out.push_str(&format!("  \"file_digest\": \"{}\",\n", header.file_digest));
    out.push_str(&format!(
        "  \"world_digest\": \"{}\",\n",
        input.linked.world_digest
    ));
    out.push_str("  \"metrics\": {\n");
    out.push_str(&format!("    \"packages\": {},\n", m.packages));
    out.push_str(&format!("    \"hot_bytes_read\": {},\n", m.hot_bytes_read));
    out.push_str(&format!(
        "    \"total_input_bytes\": {},\n",
        m.total_input_bytes
    ));
    out.push_str(&format!("    \"total_ports\": {},\n", m.total_ports));
    out.push_str(&format!(
        "    \"conservation_nets\": {},\n",
        m.conservation_nets
    ));
    out.push_str(&format!(
        "    \"total_body_instances\": {},\n",
        m.total_body_instances
    ));
    out.push_str(&format!(
        "    \"unique_folded_bodies\": {},\n",
        m.unique_folded_bodies
    ));
    out.push_str(&format!(
        "    \"folded_duplicates\": {}\n",
        m.folded_duplicates
    ));
    out.push_str("  },\n");
    out.push_str("  \"sections\": [\n");
    for (idx, sec) in sections.iter().enumerate() {
        let comma = if idx + 1 < sections.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\"kind\": \"0x{:04x}\", \"schema_ver\": {}, \"codec\": \"{}\", \"offset\": {}, \"stored_len\": {}, \"unpacked_len\": {}}}{comma}\n",
            sec.kind.as_u16(),
            sec.schema_ver,
            codec_name(sec.codec),
            sec.offset,
            sec.stored_len,
            sec.unpacked_len,
        ));
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    Ok(out)
}

impl ViewEmitter for IrEmitter {
    fn kind(&self) -> ViewKind {
        ViewKind::Ir
    }

    fn emit(&self, input: &EmitInput<'_>) -> Result<Vec<Artifact>, EmitError> {
        let air_artifact = Artifact::new("ir/design.air", input.linked.packet.bytes.clone())?;
        let summary_json = render_ir_summary_json(input)?;
        let summary_artifact = Artifact::new("ir/ir.summary.json", summary_json.into_bytes())?;
        Ok(vec![air_artifact, summary_artifact])
    }
}
