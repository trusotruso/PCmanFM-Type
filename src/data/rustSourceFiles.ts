// Loads all PCmanFM-TypeR Rust project files directly from /pcmanfm-typer/ at build time
// so the live file manager displays the exact source without duplication.
const RAW_TYPER_FILES = import.meta.glob<string>(
  '../../pcmanfm-typer/**/*.{rs,toml,md,sh}',
  { query: '?raw', import: 'default', eager: true }
);

export interface RustSourceFile {
  relPath: string; // e.g. 'src/ui/window.rs' or 'Cargo.toml'
  content: string;
}

export const RUST_TYPER_FILES: RustSourceFile[] = Object.entries(RAW_TYPER_FILES)
  .map(([absKey, content]) => ({
    relPath: absKey.replace(/^(\.\.\/)+pcmanfm-typer\//, ''),
    content: typeof content === 'string' ? content : String(content),
  }))
  .sort((a, b) => a.relPath.localeCompare(b.relPath));
