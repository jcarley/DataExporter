.DEFAULT_GOAL := help
LLVM_BIN := $(shell brew --prefix llvm 2>/dev/null)/bin
WIN_TARGET := x86_64-pc-windows-msvc

.PHONY: help setup dev build windows test test-integration clean-windows

help: ## List the targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "%-18s %s\n", $$1, $$2}'

setup: ## Install npm deps, LLVM, cargo-xwin and the Windows Rust target
	npm install
	brew list llvm >/dev/null 2>&1 || brew install llvm
	command -v cargo-xwin >/dev/null || cargo install --locked cargo-xwin
	rustup target add $(WIN_TARGET)

dev: ## Run the desktop app in dev mode (uses the repo-local sqlpackage if present)
	PATH="$(CURDIR)/.superpowers/tools:$$PATH" DOTNET_ROLL_FORWARD=Major npm run tauri dev

build: ## Build the Mac app
	npm run tauri build

windows: clean-windows ## Cross-compile dist-windows/DataExporter.exe from the Mac
	@echo "The first run downloads the Windows SDK and CRT through cargo-xwin, which accepts Microsoft's licence for them."
	PATH="$(LLVM_BIN):$(HOME)/.cargo/bin:$$PATH" npm run tauri build -- --runner cargo-xwin --target $(WIN_TARGET) --no-bundle
	mkdir -p dist-windows
	cp src-tauri/target/$(WIN_TARGET)/release/DataExporter.exe dist-windows/DataExporter.exe
	@echo "Built dist-windows/DataExporter.exe"

test: ## Run the frontend and Rust unit tests
	npm test
	cd src-tauri && cargo test

test-integration: ## Run the Docker integration suite (needs DX_PASSWORD)
	@test -n "$$DX_PASSWORD" || { echo "Set DX_PASSWORD to the sa password from docker/README.md"; exit 1; }
	cd src-tauri && PATH="$(CURDIR)/.superpowers/tools:$$PATH" DOTNET_ROLL_FORWARD=Major \
	  DX_SOURCE=localhost,14331 DX_DEST=localhost,14332 \
	  cargo test --test integration -- --ignored --test-threads=1

clean-windows: ## Remove the Windows build output
	rm -rf dist-windows src-tauri/target/$(WIN_TARGET)
