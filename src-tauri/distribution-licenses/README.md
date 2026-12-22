# Third-party licenses and notices

The installer preserves original dependency license and NOTICE files in this directory. `frontend`, `rust`, and `sdk` contain byte-for-byte copies from the actual frontend dependency installation, Cargo source cache used for the Windows build, and the SHA-verified SDK runtime archive. Build caches may include additional development or platform packages; inclusion does not imply every listed package executes at runtime.

Each group includes `inventory.json` with relative paths and SHA-256 values for final extracted MSI verification. `runtimes` contains the original license notices for the fixed Node and Bun binaries. Original upstream and third-party terms remain in force; Runqu's license does not replace them.
