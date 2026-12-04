# =============================================================================
# Muorg — developer task runner
#
#   make                 list every target
#   make doctor          check the toolchain (node, pnpm, rust, java, adb, docker)
#   make deps            install JS dependencies (root + desktop + web)
#   make desktop-dev     run the desktop app with hot reload
#   make web-dev         run the web app at http://localhost:7800
#   make server-run      run muorg-server with the release binary
#   make android-run     install + launch the app on a connected device
#
# Everything is thin wrappers around the commands the apps already use, so CI
# (`.github/workflows/build.yml`) and `make` stay in step. Run make from a
# POSIX shell — git-bash on Windows, which is also what the repo's scripts use.
#
# Toolchain:
#   desktop + web   Node 20+ and pnpm 10 (packageManager in package.json)
#   server          Rust stable; Linux also needs pkg-config libssl-dev
#                   libmp3lame-dev
#   desktop (Tauri) Tauri v2 system prerequisites
#                   https://v2.tauri.app/start/prerequisites/
#   android         JDK 17 + Android SDK, with ANDROID_HOME pointing at it
# =============================================================================

SHELL := sh

.DEFAULT_GOAL := help

# --- tools (override on the command line: make CARGO=/path/to/cargo ...) -----
PNPM   ?= pnpm
CARGO  ?= cargo
ADB    ?= adb
GRADLE ?= ./gradlew
DOCKER ?= docker

# --- paths -------------------------------------------------------------------
CLIENT  := client
WEB     := web-client
ANDROID := android-client
SERVER  := server

# The Tauri sidecar binary is named after the Rust host triple.
RUST_HOST := $(shell rustc -vV 2>/dev/null | sed -n 's/^host: //p')
SIDECAR   := $(CLIENT)/src-tauri/binaries/muorg-server-$(RUST_HOST)

SERVER_BIN := $(SERVER)/target/release/muorg-server

# Set on the command line for release targets: make release-desktop VERSION=5.4.0
VERSION ?=

# =============================================================================
##@ Getting started
# =============================================================================

.PHONY: help
help: ## Show this help
	@printf '\nMuorg - make targets\n'
	@awk 'BEGIN { FS = ":.*## " } \
		/^##@/ { printf "\n\033[1m%s\033[0m\n", substr($$0, 5); next } \
		/^[a-zA-Z0-9_.-]+:.*## / { printf "  \033[36m%-24s\033[0m %s\n", $$1, $$2 }' \
		$(MAKEFILE_LIST)
	@printf '\nTargets are prefixed by app: desktop-*, web-*, android-*, server-*.\n\n'

.PHONY: doctor
doctor: ## Check the local toolchain and Android SDK setup
	@for tool in node pnpm rustc cargo java adb docker; do \
		if command -v $$tool >/dev/null 2>&1; then \
			printf '%-12s %s\n' "$$tool" "$$($$tool --version 2>&1 | head -1)"; \
		else \
			printf '%-12s %s\n' "$$tool" "MISSING"; \
		fi; \
	done
	@printf '%-12s %s\n' ANDROID_HOME "$${ANDROID_HOME:-MISSING (set it for the Android app)}"
	@printf '%-12s %s\n' sidecar "$(if $(RUST_HOST),$(SIDECAR),unknown - rustc not on PATH)"
	@printf 'ports        server 7700 | web dev 7800 | web preview 4173 | desktop vite 5173\n'

.PHONY: deps
deps: ## Install JS dev-dependencies: root + desktop + web
	@echo "==> root (lint, shared src/ tests, API codegen)"
	$(PNPM) install
	@echo "==> desktop ($(CLIENT))"
	cd $(CLIENT) && $(PNPM) install
	@echo "==> web ($(WEB))"
	cd $(WEB) && $(PNPM) install
	@echo "==> done. Android needs no JS install: 'make android-deps'."

.PHONY: deps-ci
deps-ci: ## Same as deps, but --frozen-lockfile (what CI does)
	$(PNPM) install --frozen-lockfile
	cd $(CLIENT) && $(PNPM) install --frozen-lockfile
	cd $(WEB) && $(PNPM) install --frozen-lockfile

# =============================================================================
##@ Desktop app (client/ — Tauri 2 + Vue 3 + Rust)
# =============================================================================

.PHONY: desktop-deps
desktop-deps: ## Install desktop dependencies only
	cd $(CLIENT) && $(PNPM) install
	@echo "Also run 'make deps' once for the root manifest: the shared src/ tree"
	@echo "imports @lucide/vue, which is a root devDependency."

.PHONY: desktop-sidecar
desktop-sidecar: ## Build muorg-server and copy it to client/src-tauri/binaries
	cd $(CLIENT) && $(PNPM) run build:sidecar

.PHONY: desktop-dev
desktop-dev: ## Run the app with hot reload (builds the sidecar if it is missing)
	@test -f "$(SIDECAR)" || { \
		echo "Sidecar $(SIDECAR) is missing - building it first (cargo build --release)."; \
		$(MAKE) desktop-sidecar; \
	}
	@echo "Vite on http://localhost:5173 - the Tauri window opens when it is ready."
	@echo "Note: the sidecar is only rebuilt when missing. After changing server"
	@echo "      routes run 'make desktop-sidecar', or the app will hit 404s."
	cd $(CLIENT) && $(PNPM) run tauri dev

.PHONY: desktop-dev-mock
desktop-dev-mock: ## Run the app against the mock API (no server needed)
	cd $(CLIENT) && $(PNPM) run dev:mock

.PHONY: desktop-dev-web
desktop-dev-web: ## Run only the desktop UI in a browser (no Tauri shell)
	@echo "http://localhost:5173"
	cd $(CLIENT) && $(PNPM) run dev

.PHONY: desktop-build
desktop-build: ## Production build + installer for this OS
	cd $(CLIENT) && $(PNPM) run tauri build
	@$(MAKE) --no-print-directory desktop-artifacts

.PHONY: desktop-build-linux
desktop-build-linux: ## Production build + installer on Linux
	cd $(CLIENT) && $(PNPM) run build:linux

.PHONY: desktop-build-macos
desktop-build-macos: ## Production build + installer on macOS (aarch64 only in CI)
	cd $(CLIENT) && $(PNPM) run build:macos

.PHONY: desktop-build-windows
desktop-build-windows: ## Production build + installer on Windows
	cd $(CLIENT) && $(PNPM) run build:windows

.PHONY: desktop-artifacts
desktop-artifacts: ## List built installers under client/src-tauri/target/release/bundle
	@find $(CLIENT)/src-tauri/target/release/bundle -maxdepth 2 \
		\( -name '*.msi' -o -name '*.dmg' -o -name '*.AppImage' -o -name '*.deb' -o -name '*.rpm' \) \
		-print 2>/dev/null || echo "No installers yet - run 'make desktop-build'."

.PHONY: desktop-test
desktop-test: ## Run the desktop app's Vitest suite
	cd $(CLIENT) && $(PNPM) test

.PHONY: desktop-test-coverage
desktop-test-coverage: ## Run the desktop suite with coverage
	cd $(CLIENT) && $(PNPM) run test:coverage

.PHONY: desktop-test-rust
desktop-test-rust: ## Run the Tauri backend's cargo tests
	cd $(CLIENT) && $(PNPM) run test:rust

.PHONY: desktop-check
desktop-check: ## Type-check + cargo check + clippy + cargo tests
	cd $(CLIENT) && $(PNPM) run check

.PHONY: desktop-release
desktop-release: ## Cut a desktop-v* release: make desktop-release VERSION=5.4.0
	@test -n "$(VERSION)" || { echo "Usage: make desktop-release VERSION=x.y.z"; exit 1; }
	./scripts/release-desktop.sh "$(VERSION)"

.PHONY: desktop-clean
desktop-clean: ## Remove desktop build output (dist, target, sidecar binaries)
	rm -rf $(CLIENT)/dist $(CLIENT)/src-tauri/target $(CLIENT)/src-tauri/binaries
	rm -f $(CLIENT)/*.tsbuildinfo

# =============================================================================
##@ Web app (web-client/ — Vue 3 + Vite, served by nginx)
# =============================================================================

.PHONY: web-deps
web-deps: ## Install web app dependencies only
	cd $(WEB) && $(PNPM) install
	@echo "Also run 'make deps' once for the root manifest (shared src/ code)."

.PHONY: web-dev
web-dev: ## Run the web dev server
	@echo "http://localhost:7800"
	cd $(WEB) && $(PNPM) run dev

.PHONY: web-build
web-build: ## Type-check and build to web-client/dist
	cd $(WEB) && $(PNPM) run build
	@echo "Output: $(WEB)/dist"

.PHONY: web-preview
web-preview: ## Serve the production build locally
	@echo "http://localhost:4173"
	cd $(WEB) && $(PNPM) run preview

.PHONY: web-test
web-test: ## Run the web app's Vitest suite
	cd $(WEB) && $(PNPM) test

.PHONY: web-test-coverage
web-test-coverage: ## Run the web suite with coverage
	cd $(WEB) && $(PNPM) run test:coverage

.PHONY: web-image
web-image: ## Build the web container image (muorg-web:dev)
	$(DOCKER) build -f $(WEB)/Dockerfile -t muorg-web:dev .

.PHONY: web-clean
web-clean: ## Remove web build output
	rm -rf $(WEB)/dist
	rm -f $(WEB)/*.tsbuildinfo

# =============================================================================
##@ Android app (android-client/ — Kotlin + Compose)
# =============================================================================

.PHONY: android-config
android-config: ## Write android-client/local.properties from ANDROID_HOME
	@SDK="$${ANDROID_HOME:-$${ANDROID_SDK_ROOT}}"; \
	if [ -z "$$SDK" ]; then \
		echo "error: ANDROID_HOME (or ANDROID_SDK_ROOT) is not set."; \
		echo "       Point it at your Android SDK, e.g. ~/AppData/Local/Android/Sdk"; \
		exit 1; \
	fi; \
	printf 'sdk.dir=%s\n' "$$SDK" | tr '\\\\' '/' > $(ANDROID)/local.properties; \
	echo "Wrote $(ANDROID)/local.properties (sdk.dir=$$SDK)"

.PHONY: android-deps
android-deps: android-config ## Prepare the Android SDK config (Gradle downloads itself)
	@echo "Gradle $(GRADLE) - the wrapper fetches its distribution on first run."

.PHONY: android-build
android-build: ## Build the debug APK
	cd $(ANDROID) && $(GRADLE) assembleDebug
	@echo "APK: $(ANDROID)/app/build/outputs/apk/debug/app-debug.apk"

.PHONY: android-release-build
android-release-build: ## Build the (unsigned) release APK
	cd $(ANDROID) && $(GRADLE) assembleRelease
	@echo "APK: $(ANDROID)/app/build/outputs/apk/release/app-release-unsigned.apk"
	@echo "Signing happens in CI - see scripts/release-android.sh."

.PHONY: android-test
android-test: ## Run JVM unit tests (no device or emulator needed)
	cd $(ANDROID) && $(GRADLE) testDebugUnitTest

.PHONY: android-lint
android-lint: ## Run Android lint
	cd $(ANDROID) && $(GRADLE) lintDebug

.PHONY: android-install
android-install: ## Install the debug build on the connected device/emulator
	cd $(ANDROID) && $(GRADLE) installDebug
	@echo "Installed nl.muorg.android"

.PHONY: android-run
android-run: android-install ## Install and launch the app on the device
	$(ADB) shell am start -n nl.muorg.android/.MainActivity

.PHONY: android-logcat
android-logcat: ## Tail logcat for the running app
	$(ADB) logcat -v time --pid=$$($(ADB) shell pidof -s nl.muorg.android)

.PHONY: android-release
android-release: ## Cut an android-v* release: make android-release VERSION=5.4.0
	@test -n "$(VERSION)" || { echo "Usage: make android-release VERSION=x.y.z"; exit 1; }
	./scripts/release-android.sh "$(VERSION)"

.PHONY: android-clean
android-clean: ## Remove Android build output
	cd $(ANDROID) && $(GRADLE) clean

# =============================================================================
##@ Server (server/ — Rust + Axum)
# =============================================================================

.PHONY: server-deps
server-deps: ## Fetch/refresh the Rust crate dependencies
	cd $(SERVER) && $(CARGO) fetch
	@echo "Linux additionally needs: pkg-config libssl-dev libmp3lame-dev"

.PHONY: server-config
server-config: ## Create server/muorg-server.toml from the example (never overwrites)
	@if [ -f $(SERVER)/muorg-server.toml ]; then \
		echo "$(SERVER)/muorg-server.toml already exists - leaving it alone."; \
	else \
		cp $(SERVER)/muorg-server.example.toml $(SERVER)/muorg-server.toml; \
		echo "Created $(SERVER)/muorg-server.toml - set api_key, content_paths and cors."; \
	fi

.PHONY: server-dev
server-dev: ## Run the server in debug mode (fast rebuilds)
	cd $(SERVER) && $(CARGO) run --bin muorg-server

.PHONY: server-run
server-run: ## Run the server release binary (http://localhost:7700)
	cd $(SERVER) && $(CARGO) run --release --bin muorg-server

.PHONY: server-build
server-build: ## Build the release binary
	cd $(SERVER) && $(CARGO) build --release --bin muorg-server
	@echo "Binary: $(SERVER_BIN)"

.PHONY: server-test
server-test: ## Run the workspace test suite
	cd $(SERVER) && $(CARGO) test --workspace

.PHONY: server-check
server-check: ## cargo check the workspace
	cd $(SERVER) && $(CARGO) check --workspace

.PHONY: server-lint
server-lint: ## cargo clippy, warnings denied (what CI runs)
	cd $(SERVER) && $(CARGO) clippy --workspace -- -D clippy::all

.PHONY: server-fmt
server-fmt: ## Format the Rust sources
	cd $(SERVER) && $(CARGO) fmt --all

.PHONY: server-fmt-check
server-fmt-check: ## Check formatting without writing
	cd $(SERVER) && $(CARGO) fmt --all -- --check

.PHONY: server-image
server-image: ## Build the server container image (muorg-server:dev)
	$(DOCKER) build -t muorg-server:dev $(SERVER)

.PHONY: server-up
server-up: ## Start server/ docker-compose in the background (pulls the image)
	cd $(SERVER) && $(DOCKER) compose up -d

.PHONY: server-down
server-down: ## Stop server/ docker-compose
	cd $(SERVER) && $(DOCKER) compose down

.PHONY: server-clean
server-clean: ## Remove server build output
	cd $(SERVER) && $(CARGO) clean

# =============================================================================
##@ API contract (shared by every client)
# =============================================================================

.PHONY: api
api: ## Regenerate openapi.json + the TypeScript and Kotlin clients
	./scripts/generate-api-clients.sh
	@echo "Review and commit the regenerated files."

.PHONY: api-check
api-check: ## Fail if the generated clients are stale (what CI runs)
	./scripts/generate-api-clients.sh --check
	@node scripts/sync-lucide-icons.mjs --check

.PHONY: lint
lint: ## ESLint across src/, client/src, web-client/src and scripts/
	$(PNPM) run lint

.PHONY: lint-fix
lint-fix: ## ESLint with --fix
	$(PNPM) run lint:fix

.PHONY: smoke
smoke: ## Run the shared tests and smoke the API against a live server
	$(PNPM) run test:coverage
	./scripts/smoke-api.sh

# =============================================================================
##@ Everything
# =============================================================================

.PHONY: build
build: ## Build all four apps (installers/APK/release binary — slow)
	$(MAKE) --no-print-directory web-build
	$(MAKE) --no-print-directory android-build
	$(MAKE) --no-print-directory server-build
	$(MAKE) --no-print-directory desktop-build

.PHONY: test
test: ## Run every test suite (shared, desktop, web, android, server)
	$(MAKE) --no-print-directory smoke
	$(MAKE) --no-print-directory desktop-test
	$(MAKE) --no-print-directory desktop-test-rust
	$(MAKE) --no-print-directory web-test
	$(MAKE) --no-print-directory android-test
	$(MAKE) --no-print-directory server-test

.PHONY: check
check: ## Everything CI checks: API contract, lint, per-app checks and tests
	$(MAKE) --no-print-directory api-check
	$(MAKE) --no-print-directory lint
	$(PNPM) run test:coverage
	$(MAKE) --no-print-directory desktop-check desktop-test
	$(MAKE) --no-print-directory web-build web-test
	$(MAKE) --no-print-directory android-lint android-test
	$(MAKE) --no-print-directory server-check server-lint server-test
	@echo "All checks passed."

.PHONY: clean
clean: ## Remove build output for all four apps
	$(MAKE) --no-print-directory desktop-clean
	$(MAKE) --no-print-directory web-clean
	$(MAKE) --no-print-directory android-clean
	$(MAKE) --no-print-directory server-clean

.PHONY: distclean
distclean: clean ## clean + remove node_modules and caches
	rm -rf node_modules $(CLIENT)/node_modules $(WEB)/node_modules
	rm -rf $(ANDROID)/.gradle $(ANDROID)/build $(ANDROID)/app/build
	rm -f $(ANDROID)/local.properties
