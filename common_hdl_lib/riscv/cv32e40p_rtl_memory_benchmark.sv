module cv32e40p_rtl_memory_benchmark (
    input  logic        clk_i,
    input  logic        rst_ni,
    output logic        done_o,
    output logic [31:0] signature_o
);

  logic        instr_req;
  logic        instr_rvalid;
  logic [31:0] instr_addr;
  logic [31:0] instr_addr_q;
  logic [31:0] instr_rdata;
  logic        data_req;
  logic        data_rvalid;
  logic        data_we;
  logic [ 3:0] data_be;
  logic [31:0] data_addr;
  logic [31:0] data_wdata;
  logic [31:0] data_rdata;

  function automatic logic [31:0] instruction(input logic [31:0] address);
    case (address)
      32'h00: instruction = 32'h0000_10b7;
      32'h04: instruction = 32'h0001_8137;
      32'h08: instruction = 32'h6a01_0113;
      32'h0c: instruction = 32'h0011_8193;
      32'h10: instruction = 32'hfff1_0113;
      32'h14: instruction = 32'hfe01_1ce3;
      32'h18: instruction = 32'h0030_a023;
      32'h1c: instruction = 32'h0000_2237;
      32'h20: instruction = 32'h0010_0293;
      32'h24: instruction = 32'h0052_2023;
      default: instruction = 32'h0000_006f;
    endcase
  endfunction

  assign instr_rdata = instruction(instr_addr_q);
  assign data_rdata = 32'h0000_0000;

  always_ff @(posedge clk_i or negedge rst_ni) begin
    if (!rst_ni) begin
      instr_rvalid <= 1'b0;
      instr_addr_q <= 32'h0000_0000;
      data_rvalid  <= 1'b0;
      done_o       <= 1'b0;
      signature_o  <= 32'h0000_0000;
    end else begin
      instr_rvalid <= instr_req;
      if (instr_req) instr_addr_q <= instr_addr;
      data_rvalid  <= data_req;
      if (data_req && data_we) begin
        if (data_addr == 32'h0000_1000) signature_o <= data_wdata;
        if (data_addr == 32'h0000_2000) done_o <= 1'b1;
      end
    end
  end

  cv32e40p_obi_benchmark core (
      .clk_i,
      .rst_ni,
      .instr_req_o(instr_req),
      .instr_gnt_i(instr_req),
      .instr_rvalid_i(instr_rvalid),
      .instr_addr_o(instr_addr),
      .instr_rdata_i(instr_rdata),
      .data_req_o(data_req),
      .data_gnt_i(data_req),
      .data_rvalid_i(data_rvalid),
      .data_we_o(data_we),
      .data_be_o(data_be),
      .data_addr_o(data_addr),
      .data_wdata_o(data_wdata),
      .data_rdata_i(data_rdata)
  );

endmodule
