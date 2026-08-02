# ------------------------------------------------------------------------------
# 1BRC benchmark Makefile
#
# Local targets (run on your Mac):   sync, pull_profile, show_samply, ssh, key_perms
# Remote targets (run on the EC2):   build, warm, bench, profile
#
# Same file lives on both machines (it gets synced), so it carries both sets.
# ------------------------------------------------------------------------------

# --- Local build / benchmark config -------------------------------------------
BIN    := ./target/release/hanoy
DATA   := measurements.txt
WARMUP := 1
RUNS   := 3

# --- Remote (EC2) connection config -------------------------------------------
EC2_HOST   := 52.193.211.199
EC2_PORT   := 22
EC2_USER   := ubuntu
PEM        := MacbookM2Pro.pem
REMOTE_DIR := /home/$(EC2_USER)/1brc-hanoy

SSH  := ssh -i $(PEM) -p $(EC2_PORT) -o StrictHostKeyChecking=accept-new
RSYNC_SSH := ssh -i $(PEM) -p $(EC2_PORT) -o StrictHostKeyChecking=accept-new

# Files/dirs never copied to or from the remote.
EXCLUDES := \
	--exclude='.git' \
	--exclude='target' \
	--exclude='$(DATA)' \
	--exclude='measurements-100m.txt' \
	--exclude='*.pem' \
	--exclude='.idea' \
	--exclude='profile.json.gz' \
	--exclude='cpu-counters.trace'

# ==============================================================================
# LOCAL TARGETS (run these on the Mac)
# ==============================================================================

.PHONY: provision sync push_data pull_profile show_samply ssh key_perms

# One-time (idempotent) setup of a fresh Ubuntu EC2: build tools, Rust nightly,
# hyperfine, samply, and perf_event permissions. Pushes code first so the
# setup script is present remotely.
provision: sync
	$(SSH) $(EC2_USER)@$(EC2_HOST) 'bash $(REMOTE_DIR)/scripts/setup.sh'

# Push code up to the EC2 (never sends the huge data file or build artifacts).
sync: key_perms
	$(SSH) $(EC2_USER)@$(EC2_HOST) 'mkdir -p $(REMOTE_DIR)'
	rsync -avz --delete -e "$(RSYNC_SSH)" $(EXCLUDES) \
		./ $(EC2_USER)@$(EC2_HOST):$(REMOTE_DIR)/

# One-time upload of the ~14GB data file. Resumable: re-run to continue if the
# connection drops. rsync skips it on `make sync` (it's excluded there).
push_data: key_perms
	$(SSH) $(EC2_USER)@$(EC2_HOST) 'mkdir -p $(REMOTE_DIR)'
	rsync -avhz --partial --inplace --progress -e "$(RSYNC_SSH)" \
		$(DATA) $(EC2_USER)@$(EC2_HOST):$(REMOTE_DIR)/$(DATA)

# Pull the samply profile back down from the EC2 to the Mac.
pull_profile: key_perms
	rsync -avz -e "$(RSYNC_SSH)" \
		$(EC2_USER)@$(EC2_HOST):$(REMOTE_DIR)/profile.json.gz ./profile.json.gz

# Open the pulled profile in the browser, same as a local samply run.
show_samply:
	samply load profile.json.gz

# Convenience: shell into the EC2, dropped in the repo dir.
ssh: key_perms
	$(SSH) -t $(EC2_USER)@$(EC2_HOST) 'cd $(REMOTE_DIR); exec $$SHELL -l'

# SSH refuses keys that are group/world readable; enforce 0600.
key_perms:
	@chmod 600 $(PEM)

# ==============================================================================
# REMOTE TARGETS (run these on the EC2, after `make sync`)
# ==============================================================================

.PHONY: build warm bench profile

build:
	cargo build --release

# Pull the data file into the OS page cache so timing is CPU-bound, not disk-bound.
warm:
	cat $(DATA) > /dev/null

# Build, warm cache, then benchmark the release binary.
bench: build warm
	hyperfine -w $(WARMUP) -r $(RUNS) $(BIN)

# Record a profile headlessly (no server/browser) into profile.json.gz.
# Pull it to the Mac with `make pull_profile`, view with `make show_samply`.
profile: build warm
	samply record --save-only -o profile.json.gz $(BIN) > /dev/null
