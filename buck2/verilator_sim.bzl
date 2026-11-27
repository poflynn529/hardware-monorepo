load("//buck2:system_verilog.bzl", "SvSourcesInfo", "collect_transitive_sv", "slang_order_cmd")

VerilatorModelInfo = provider(fields = {
    "lib": provider_field(typing.Any),
    "include_dir": provider_field(typing.Any),
    "json_ast": provider_field(typing.Any),
    "top_module": provider_field(typing.Any),
    "trace": provider_field(typing.Any),
})

def _generate_source_order(ctx, sources, include_dirs, source_order):
    ctx.actions.run(
        slang_order_cmd(sources, include_dirs, ctx.attrs.top_module, source_order.as_output()),
        category = "sv_order",
    )
def _add_design_args(args, ctx, include_dirs, blackboxes):
    args.extend(ctx.attrs.compile_args)
    for key, value in ctx.attrs.parameters.items():
        args.append("-G{}={}".format(key, value))
    for d in include_dirs:
        args.append(cmd_args("+incdir+", d, delimiter = ""))
    args.extend(blackboxes)

def _generate_verilator_json(ctx, sources, blackboxes, include_dirs, source_order, json_ast, json_meta):
    json_args = [
        "verilator",
        "--json-only",
        "--json-only-output",
        json_ast.as_output(),
        "--json-only-meta-output",
        json_meta.as_output(),
        "--top-module",
        ctx.attrs.top_module,
    ]
    json_args.extend(["-f", source_order])
    _add_design_args(json_args, ctx, include_dirs, blackboxes)

    ctx.actions.run(
        cmd_args(json_args, hidden = sources + blackboxes + include_dirs),
        category = "verilator_json",
    )

def _generate_verilator_cpp(ctx, sources, blackboxes, include_dirs, source_order, generated_dir):
    args = [
        "verilator",
        "-cc",
        "--public-flat-rw",
        "--prefix",
        "Vtop",
        "-CFLAGS",
        "-fPIC",
        "--top-module",
        ctx.attrs.top_module,
        "--timescale",
        "1ns/1ps",
        "-Mdir",
        generated_dir.as_output(),
        "-f",
        source_order,
    ]
    if ctx.attrs.vpi:
        args.append("--vpi")
    if ctx.attrs.trace:
        args.extend(["--trace", "--trace-fst", "--trace-structs"])
    _add_design_args(args, ctx, include_dirs, blackboxes)

    ctx.actions.run(
        cmd_args(args, hidden = sources + blackboxes + include_dirs),
        category = "verilator_generate",
    )

def _compile_verilator_model(ctx, generated_dir, lib):
    build_script = ctx.actions.write(
        "verilator_compile.sh",
        cmd_args(
            "#!/bin/bash",
            "set -euo pipefail",
            "WORK=$(mktemp -d)",
            "trap 'rm -rf \"$WORK\"' EXIT",
            cmd_args("cp -R", generated_dir, "$WORK/generated", delimiter = " "),
            "make -C $WORK/generated -f Vtop.mk -j {}".format(ctx.attrs.build_jobs),
            cmd_args("cp $WORK/generated/Vtop__ALL.a", lib.as_output(), delimiter = " "),
            delimiter = "\n",
        ),
        is_executable = True,
    )
    ctx.actions.run(
        cmd_args(["bash", build_script], hidden = [generated_dir, lib.as_output()]),
        category = "verilator_compile",
    )

def _verilator_model_impl(ctx: AnalysisContext) -> list[Provider]:
    if ctx.attrs.vpi_access and not ctx.attrs.vpi:
        fail("vpi_access requires vpi")
    lib = ctx.actions.declare_output("Vtop__ALL.a")
    generated_dir = ctx.actions.declare_output("generated", dir = True)
    source_order = ctx.actions.declare_output("sv_order.txt")
    json_ast = ctx.actions.declare_output("Vtop.tree.json")
    json_meta = ctx.actions.declare_output("Vtop.tree.meta.json")

    sources, blackboxes, include_dirs = collect_transitive_sv(ctx, ctx.attrs.deps)
    _generate_source_order(ctx, sources, include_dirs, source_order)
    _generate_verilator_json(ctx, sources, blackboxes, include_dirs, source_order, json_ast, json_meta)
    _generate_verilator_cpp(ctx, sources, blackboxes, include_dirs, source_order, generated_dir)
    _compile_verilator_model(ctx, generated_dir, lib)

    model = VerilatorModelInfo(
        lib = lib,
        include_dir = generated_dir,
        json_ast = json_ast,
        top_module = ctx.attrs.top_module,
        trace = ctx.attrs.trace,
    )
    ffi_lib, rust_bindings = _generate_verilator_ffi(ctx, model)

    return [
        DefaultInfo(
            default_output = lib,
            sub_targets = {
                "ffi": [DefaultInfo(default_output = ffi_lib)],
                "rust_bindings": [DefaultInfo(default_output = rust_bindings)],
            },
        ),
        model,
    ]

_verilator_model = rule(
    impl = _verilator_model_impl,
    attrs = {
        "top_module": attrs.string(),
        "deps": attrs.list(attrs.dep(providers = [SvSourcesInfo])),
        "parameters": attrs.dict(key = attrs.string(), value = attrs.string(), default = {}),
        "compile_args": attrs.list(attrs.string(), default = []),
        "build_jobs": attrs.int(default = 4),
        "trace": attrs.bool(default = True),
        "vpi": attrs.bool(default = True),
        "vpi_access": attrs.bool(default = False),
        "generator": attrs.exec_dep(default = "//testbench_lib/framework:verilator_ffi_generator"),
    },
)

def _generate_verilator_ffi(ctx: AnalysisContext, model: VerilatorModelInfo) -> (Artifact, Artifact):
    lib = ctx.actions.declare_output("libverilator_ffi.a")
    ffi_lib = ctx.actions.declare_output("libverilator_runtime_ffi.a")
    generated_cpp = ctx.actions.declare_output("verilator_ffi.cpp")
    rust_bindings = ctx.actions.declare_output("verilator_bindings.rs")

    generator_args = cmd_args(
        ctx.attrs.generator[RunInfo],
        model.json_ast,
        model.top_module,
        "Vtop",
        generated_cpp.as_output(),
        rust_bindings.as_output(),
        delimiter = " ",
    )
    if ctx.attrs.vpi_access:
        generator_args.add("--vpi")

    vpi_compile = ""
    vpi_object = ""
    if ctx.attrs.vpi_access:
        vpi_compile = "g++ -std=c++17 -O3 -fPIC -I$VERILATOR_ROOT/include -I$VERILATOR_ROOT/include/vltstd -c $VERILATOR_ROOT/include/verilated_vpi.cpp -o $WORK/verilated_vpi.o &\nPIDS=\"$PIDS $!\""
        vpi_object = " $WORK/verilated_vpi.o"

    script = ctx.actions.write(
        "build_verilator_ffi.sh",
        cmd_args(
            "#!/bin/bash",
            "set -euo pipefail",
            "WORK=$(mktemp -d)",
            "trap 'rm -rf \"$WORK\"' EXIT",
            "VERILATOR_ROOT=$(verilator --getenv VERILATOR_ROOT)",
            generator_args,
            cmd_args(
                cmd_args(
                    "g++ -std=c++17 -O3 -fPIC -I",
                    model.include_dir,
                    "-I$VERILATOR_ROOT/include -I$VERILATOR_ROOT/include/vltstd",
                    "-c",
                    generated_cpp.as_output(),
                    "-o $WORK/ffi.o",
                    delimiter = " ",
                ),
                " &",
                delimiter = "",
            ),
            "PIDS=$!",
            "g++ -std=c++17 -O3 -fPIC -I$VERILATOR_ROOT/include -I$VERILATOR_ROOT/include/vltstd -c $VERILATOR_ROOT/include/verilated.cpp -o $WORK/verilated.o &",
            "PIDS=\"$PIDS $!\"",
            "g++ -std=c++17 -O3 -fPIC -I$VERILATOR_ROOT/include -I$VERILATOR_ROOT/include/vltstd -c $VERILATOR_ROOT/include/verilated_threads.cpp -o $WORK/verilated_threads.o &",
            "PIDS=\"$PIDS $!\"",
            "g++ -std=c++17 -O3 -fPIC -I$VERILATOR_ROOT/include -I$VERILATOR_ROOT/include/vltstd -c $VERILATOR_ROOT/include/verilated_fst_c.cpp -o $WORK/verilated_fst_c.o &",
            "PIDS=\"$PIDS $!\"",
            vpi_compile,
            "for PID in $PIDS; do wait $PID; done",
            "ar rcs $WORK/ffi.a $WORK/ffi.o $WORK/verilated.o $WORK/verilated_threads.o $WORK/verilated_fst_c.o{}".format(vpi_object),
            cmd_args("cp $WORK/ffi.a", ffi_lib.as_output(), delimiter = " "),
            delimiter = "\n",
        ),
        is_executable = True,
    )

    ctx.actions.run(
        cmd_args(["bash", script], hidden = [ctx.attrs.generator[RunInfo], model.include_dir, model.json_ast, ffi_lib.as_output(), generated_cpp.as_output(), rust_bindings.as_output()]),
        category = "verilator_ffi_compile",
    )

    merge_script = ctx.actions.write(
        "merge_verilator_ffi.sh",
        cmd_args(
            "#!/bin/bash",
            "set -euo pipefail",
            "WORK=$(mktemp -d)",
            "trap 'rm -rf \"$WORK\"' EXIT",
            cmd_args("cp", model.lib, "$WORK/model.a", delimiter = " "),
            cmd_args("cp", ffi_lib, "$WORK/ffi.a", delimiter = " "),
            "printf 'create combined.a\\naddlib model.a\\naddlib ffi.a\\nsave\\nend\\n' | (cd $WORK && ar -M)",
            cmd_args("cp $WORK/combined.a", lib.as_output(), delimiter = " "),
            delimiter = "\n",
        ),
        is_executable = True,
    )

    ctx.actions.run(
        cmd_args(["bash", merge_script], hidden = [model.lib, ffi_lib, lib.as_output()]),
        category = "verilator_ffi_merge",
    )

    return lib, rust_bindings

def verilator_model(name, visibility = [], rust_crate = None, **kwargs):
    _verilator_model(
        name = name,
        visibility = visibility,
        **kwargs
    )

    binding_name = name[:-len("_model")] if name.endswith("_model") else name

    native.prebuilt_cxx_library(
        name = binding_name + "_ffi",
        static_lib = ":{}[ffi]".format(name),
        exported_linker_flags = [
            "-ldl",
            "-lpthread",
            "-lstdc++",
            "-lz",
        ],
        visibility = visibility,
    )
    native.rust_library(
        name = binding_name + "_rs_dut",
        crate = rust_crate if rust_crate else binding_name + "_rs_dut",
        mapped_srcs = {
            ":{}[rust_bindings]".format(name): "lib.rs",
        },
        crate_root = "lib.rs",
        edition = "2021",
        deps = [
            ":" + binding_name + "_ffi",
            "//testbench_lib/framework:simulation",
            "//testbench_lib/framework:verilator_ports",
        ],
        visibility = visibility,
    )
