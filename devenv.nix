{ inputs, pkgs, ... }:

{
  overlays = [ inputs.js-toolchain-overlay.overlays.default ];

  languages = {
    javascript = {
      enable = true;
      package = pkgs.node-bin.majors."26";
      pnpm = {
        enable = true;
        package = pkgs.pnpm-bin.majors."12";
      };
      lsp.package = pkgs.vtsls;
    };

    rust = {
      enable = true;
      toolchainFile = ./rust-toolchain.toml;
    };
  };

  packages = with pkgs; [
    binaryen
    just
    nixd
    python3
    wasm-bindgen-cli_0_2_130
    vscode-langservers-extracted
  ];
}
