//! Generate C++ and Rust bindings for a Verilator model from Verilator's JSON AST.
//!
//! Verilator's JSON supplies the HDL port names, directions, and resolved packed widths.
//! The generated translation unit accesses the corresponding public members of
//! Verilator's top-level C++ class and exposes model-independent `extern "C"`
//! functions for Rust.

use clap::Parser;
use indoc::formatdoc;
use serde_json::Value;
use std::{collections::HashMap, error::Error, fs, path::PathBuf};

#[derive(Parser)]
#[command(about = "Generate a C ABI for a Verilator model from its JSON AST")]
struct Args {
    /// Verilator JSON AST produced by --json-only.
    json_path: PathBuf,

    /// SystemVerilog name of the top module in the JSON AST.
    top_module: String,

    /// Generated Verilator C++ class name, such as Vtop.
    top_class: String,

    /// Destination for the generated C++ translation unit.
    cpp_output_path: PathBuf,

    /// Destination for the generated Rust bindings.
    rust_output_path: PathBuf,

    /// Access ports through cached VPI handles instead of direct C++ members.
    #[arg(long)]
    vpi: bool,
}

#[derive(Clone, Copy)]
enum Direction {
    Input,
    Output,
    Inout,
}

impl Direction {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "INPUT" => Some(Self::Input),
            "OUTPUT" => Some(Self::Output),
            "INOUT" => Some(Self::Inout),
            _ => None,
        }
    }

    fn writable(self) -> bool {
        matches!(self, Self::Input | Self::Inout)
    }

    fn c_name(self) -> &'static str {
        match self {
            Self::Input => "IN",
            Self::Output => "OUT",
            Self::Inout => "INOUT",
        }
    }

    fn rust_wrapper(self) -> &'static str {
        match self {
            Self::Input => "Input",
            Self::Output => "Output",
            Self::Inout => "Inout",
        }
    }

    fn rust_pointer(self) -> &'static str {
        match self {
            Self::Input | Self::Inout => "*mut",
            Self::Output => "*const",
        }
    }
}

struct Port {
    name: String,
    direction: Direction,
    width: usize,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();

    let ast: Value = serde_json::from_slice(&fs::read(args.json_path)?)?;
    let ports = parse_ports(&ast, &args.top_module)?;
    let symbol_prefix = format!("vffi_{}", args.top_module);
    let (cpp, rust) = if args.vpi {
        (
            generate_vpi_cpp(&args.top_class, &symbol_prefix, &ports),
            generate_vpi_rust(&symbol_prefix, &ports),
        )
    } else {
        (
            generate_cpp(&args.top_class, &symbol_prefix, &ports),
            generate_rust(&symbol_prefix, &ports),
        )
    };
    fs::write(args.cpp_output_path, cpp)?;
    fs::write(args.rust_output_path, rust)?;
    Ok(())
}

fn parse_ports(ast: &Value, top_module: &str) -> Result<Vec<Port>, Box<dyn Error>> {
    let widths = parse_type_widths(ast)?;
    let module = find_top_module(ast, top_module)?;
    let statements = module
        .get("stmtsp")
        .and_then(Value::as_array)
        .ok_or("top module has no statements")?;

    let mut ports = Vec::new();
    for variable in statements {
        if let Some(port) = parse_port(variable, &widths)? {
            ports.push(port);
        }
    }

    if ports.is_empty() {
        return Err(format!("top module {top_module:?} has no ports").into());
    }
    Ok(ports)
}

fn parse_type_widths(ast: &Value) -> Result<HashMap<&str, usize>, Box<dyn Error>> {
    let miscellaneous = ast
        .get("miscsp")
        .and_then(Value::as_array)
        .ok_or("Verilator JSON has no miscsp array")?;
    let type_table = miscellaneous
        .iter()
        .find(|node| node.get("type").and_then(Value::as_str) == Some("TYPETABLE"))
        .ok_or("Verilator JSON miscsp array has no TYPETABLE")?;
    let types = type_table
        .get("typesp")
        .and_then(Value::as_array)
        .ok_or("Verilator TYPETABLE has no typesp array")?;

    types
        .iter()
        .filter(|ty| ty.get("type").and_then(Value::as_str) == Some("BASICDTYPE"))
        .map(|ty| -> Result<(&str, usize), Box<dyn Error>> {
            let address = ty
                .get("addr")
                .and_then(Value::as_str)
                .ok_or("Verilator BASICDTYPE has no addr")?;
            let width = match ty.get("range").and_then(Value::as_str) {
                None => 1,
                Some(range) => parse_range(range)?,
            };
            Ok((address, width))
        })
        .collect()
}

fn find_top_module<'a>(ast: &'a Value, top_module: &str) -> Result<&'a Value, Box<dyn Error>> {
    ast.get("modulesp")
        .and_then(Value::as_array)
        .and_then(|modules| {
            modules
                .iter()
                .find(|module| module.get("name").and_then(Value::as_str) == Some(top_module))
        })
        .ok_or_else(|| format!("top module {top_module:?} not found").into())
}

fn parse_port(
    variable: &Value,
    widths: &HashMap<&str, usize>,
) -> Result<Option<Port>, Box<dyn Error>> {
    if variable.get("type").and_then(Value::as_str) != Some("VAR")
        || variable.get("varType").and_then(Value::as_str) != Some("PORT")
    {
        return Ok(None);
    }

    let name = variable
        .get("name")
        .and_then(Value::as_str)
        .ok_or("port has no name")?;
    let direction_text = variable
        .get("direction")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("port {name} has no direction"))?;
    let direction = Direction::parse(direction_text)
        .ok_or_else(|| format!("unsupported direction {direction_text:?} on port {name}"))?;
    let dtype = variable
        .get("dtypep")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("port {name} has no datatype reference"))?;
    let width = *widths
        .get(dtype)
        .ok_or_else(|| format!("unsupported datatype {dtype} on port {name}"))?;
    if width > 64 {
        return Err(format!(
            "port {name} is {width} bits; wide-port ABI generation is not implemented"
        )
        .into());
    }

    Ok(Some(Port {
        name: name.to_owned(),
        direction,
        width,
    }))
}

fn parse_range(range: &str) -> Result<usize, Box<dyn Error>> {
    let (left, right) = range
        .split_once(':')
        .ok_or_else(|| format!("unsupported packed range {range:?}"))?;
    let left: i64 = left.parse()?;
    let right: i64 = right.parse()?;
    Ok((left - right).unsigned_abs() as usize + 1)
}

fn c_type(width: usize) -> &'static str {
    match width {
        1..=8 => "uint8_t",
        9..=16 => "uint16_t",
        17..=32 => "uint32_t",
        33..=64 => "uint64_t",
        _ => unreachable!("port widths were validated while parsing"),
    }
}

fn rust_type(width: usize) -> &'static str {
    match width {
        1..=8 => "u8",
        9..=16 => "u16",
        17..=32 => "u32",
        33..=64 => "u64",
        _ => unreachable!("port widths were validated while parsing"),
    }
}

fn generate_cpp(top_class: &str, symbol_prefix: &str, ports: &[Port]) -> String {
    let fields: String = ports
        .iter()
        .map(|port| {
            let const_qualifier = if port.direction.writable() {
                ""
            } else {
                "const "
            };
            format!(
                "    {const_qualifier}{}* {}; // {} bits, {}\n",
                c_type(port.width),
                port.name,
                port.width,
                port.direction.c_name(),
            )
        })
        .collect();
    let initializers: String = ports
        .iter()
        .map(|port| format!("        &model->{},\n", port.name))
        .collect();

    formatdoc!(
        r#"
        // Generated by testbench_lib/framework/verilator_ffi_generator.rs. Do not edit.
        #include "{top_class}.h"
        #include <cstdint>

        struct VffiDut {{
            void* model;
        {fields}}};

        extern "C" VffiDut {symbol_prefix}_create() {{
            auto* model = new {top_class}("rust_testbench");
            return {{
                model,
        {initializers}    }};
        }}

        extern "C" void {symbol_prefix}_destroy(void* opaque) {{ delete static_cast<{top_class}*>(opaque); }}
        extern "C" void {symbol_prefix}_eval(void* opaque) {{ static_cast<{top_class}*>(opaque)->eval(); }}
        "#
    )
}

fn generate_vpi_cpp(top_class: &str, symbol_prefix: &str, ports: &[Port]) -> String {
    let fields: String = ports
        .iter()
        .map(|port| {
            format!(
                "    void* {}; // {} bits, {}\n",
                port.name,
                port.width,
                port.direction.c_name()
            )
        })
        .collect();
    let handles: String = ports
        .iter()
        .map(|port| {
            format!(
                "        vpi_handle_by_name(const_cast<PLI_BYTE8*>(\"rust_testbench.TOP.{}\"), nullptr),\n",
                port.name,
            )
        })
        .collect();

    formatdoc!(
        r#"
        // Generated by testbench_lib/framework/verilator_ffi_generator.rs. Do not edit.
        #include "{top_class}.h"
        #include "verilated_vpi.h"
        #include <cstdint>

        struct VffiDut {{
            void* model;
        {fields}}};

        extern "C" VffiDut {symbol_prefix}_create() {{
            auto* model = new {top_class}("rust_testbench");
            model->eval();
            return {{
                model,
        {handles}    }};
        }}

        extern "C" void {symbol_prefix}_destroy(void* opaque) {{ delete static_cast<{top_class}*>(opaque); }}
        extern "C" void {symbol_prefix}_eval(void* opaque) {{ static_cast<{top_class}*>(opaque)->eval(); }}

        extern "C" uint64_t {symbol_prefix}_vpi_get(void* opaque) {{
            s_vpi_value value = {{}};
            value.format = vpiVectorVal;
            vpi_get_value(static_cast<vpiHandle>(opaque), &value);
            return static_cast<uint64_t>(value.value.vector[0].aval) |
                   (static_cast<uint64_t>(value.value.vector[1].aval) << 32);
        }}

        extern "C" void {symbol_prefix}_vpi_put(void* opaque, uint64_t raw) {{
            s_vpi_vecval words[2] = {{
                {{static_cast<PLI_UINT32>(raw), 0}},
                {{static_cast<PLI_UINT32>(raw >> 32), 0}},
            }};
            s_vpi_value value = {{}};
            value.format = vpiVectorVal;
            value.value.vector = words;
            vpi_put_value(static_cast<vpiHandle>(opaque), &value, nullptr, vpiNoDelay);
        }}
        "#
    )
}

fn generate_vpi_rust(symbol_prefix: &str, ports: &[Port]) -> String {
    let port_fields: String = ports
        .iter()
        .map(|port| {
            format!(
                "    pub {}: {}<{}>,\n",
                port.name,
                port.direction.rust_wrapper(),
                rust_type(port.width),
            )
        })
        .collect();
    let raw_fields: String = ports
        .iter()
        .map(|port| format!("    {}: *mut c_void,\n", port.name))
        .collect();
    let initializers: String = ports
        .iter()
        .map(|port| {
            let functions = match port.direction {
                Direction::Input => format!("{symbol_prefix}_vpi_put"),
                Direction::Output => format!("{symbol_prefix}_vpi_get"),
                Direction::Inout => format!("{symbol_prefix}_vpi_get, {symbol_prefix}_vpi_put"),
            };
            format!(
                "                {}: {}::from_vpi(raw.{}, {}, owner.clone()),\n",
                port.name,
                port.direction.rust_wrapper(),
                port.name,
                functions,
            )
        })
        .collect();
    let input_defaults: String = ports
        .iter()
        .filter(|port| port.direction.writable())
        .map(|port| format!("        ports.{}.drive(0);\n", port.name))
        .collect();

    formatdoc!(
        r#"
        // Generated by testbench_lib/framework/verilator_ffi_generator.rs. Do not edit.
        use std::{{ffi::c_void, rc::Rc}};
        pub use verilator_ports::{{Inout, Input, Output}};
        use verilator_ports::ModelOwner;

        #[repr(C)]
        struct RawDut {{
            model: *mut c_void,
        {raw_fields}}}

        unsafe extern "C" {{
            fn {symbol_prefix}_create() -> RawDut;
            fn {symbol_prefix}_destroy(model: *mut c_void);
            fn {symbol_prefix}_eval(model: *mut c_void);
            fn {symbol_prefix}_vpi_get(handle: *mut c_void) -> u64;
            fn {symbol_prefix}_vpi_put(handle: *mut c_void, value: u64);
        }}

        pub struct Model {{
            owner: Rc<ModelOwner>,
        }}

        impl Model {{
            #[inline]
            pub fn eval(&mut self) {{
                unsafe {{ {symbol_prefix}_eval(self.owner.as_ptr()) }};
            }}
        }}

        impl simulation::SimulationModel for Model {{
            #[inline]
            fn eval(&mut self) {{ Self::eval(self); }}
        }}

        pub struct Ports {{
        {port_fields}}}

        pub struct Dut {{
            pub model: Model,
            pub ports: Ports,
        }}

        impl Dut {{
            pub fn new() -> Self {{
                let raw = unsafe {{ {symbol_prefix}_create() }};
                let owner = Rc::new(unsafe {{ ModelOwner::new(raw.model, {symbol_prefix}_destroy) }});
                let mut ports = unsafe {{
                    Ports {{
        {initializers}            }}
                }};
        {input_defaults}        let mut model = Model {{ owner }};
                model.eval();
                Self {{ model, ports }}
            }}
        }}

        impl Default for Dut {{
            fn default() -> Self {{ Self::new() }}
        }}
        "#
    )
}

fn generate_rust(symbol_prefix: &str, ports: &[Port]) -> String {
    let wrappers = [Direction::Inout, Direction::Input, Direction::Output]
        .into_iter()
        .filter(|direction| {
            ports
                .iter()
                .any(|port| port.direction.rust_wrapper() == direction.rust_wrapper())
        })
        .map(Direction::rust_wrapper)
        .collect::<Vec<_>>()
        .join(", ");
    let raw_fields: String = ports
        .iter()
        .map(|port| {
            format!(
                "    {}: {} {},\n",
                port.name,
                port.direction.rust_pointer(),
                rust_type(port.width),
            )
        })
        .collect();
    let port_fields: String = ports
        .iter()
        .map(|port| {
            format!(
                "    pub {}: {}<{}>,\n",
                port.name,
                port.direction.rust_wrapper(),
                rust_type(port.width),
            )
        })
        .collect();
    let initializers: String = ports
        .iter()
        .map(|port| {
            format!(
                "                {}: {}::from_raw(raw.{}, owner.clone()),\n",
                port.name,
                port.direction.rust_wrapper(),
                port.name,
            )
        })
        .collect();
    let input_defaults: String = ports
        .iter()
        .filter(|port| port.direction.writable())
        .map(|port| format!("        ports.{}.drive(0);\n", port.name))
        .collect();

    formatdoc!(
        r#"
        // Generated by testbench_lib/framework/verilator_ffi_generator.rs. Do not edit.
        use std::{{ffi::c_void, rc::Rc}};
        pub use verilator_ports::{{{wrappers}}};
        use verilator_ports::ModelOwner;

        #[repr(C)]
        struct RawDut {{
            model: *mut c_void,
        {raw_fields}}}

        unsafe extern "C" {{
            fn {symbol_prefix}_create() -> RawDut;
            fn {symbol_prefix}_destroy(model: *mut c_void);
            fn {symbol_prefix}_eval(model: *mut c_void);
        }}

        pub struct Model {{
            owner: Rc<ModelOwner>,
        }}

        impl Model {{
            #[inline]
            pub fn eval(&mut self) {{
                unsafe {{ {symbol_prefix}_eval(self.owner.as_ptr()) }};
            }}
        }}

        impl simulation::SimulationModel for Model {{
            #[inline]
            fn eval(&mut self) {{
                Self::eval(self);
            }}
        }}

        pub struct Ports {{
        {port_fields}}}

        pub struct Dut {{
            pub model: Model,
            pub ports: Ports,
        }}

        impl Dut {{
            pub fn new() -> Self {{
                let raw = unsafe {{ {symbol_prefix}_create() }};
                let owner = Rc::new(unsafe {{ ModelOwner::new(raw.model, {symbol_prefix}_destroy) }});
                let mut ports = unsafe {{
                    Ports {{
        {initializers}            }}
                }};
        {input_defaults}        let mut model = Model {{ owner }};
                model.eval();
                Self {{ model, ports }}
            }}
        }}

        impl Default for Dut {{
            fn default() -> Self {{
                Self::new()
            }}
        }}
        "#
    )
}
