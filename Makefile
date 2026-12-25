# Everything you need to build and run. "make" shows this list.

help:            ## Show this list
	@grep -E '^[a-z-]+:.*##' Makefile | sed 's/:.*## /\t/' | expand -t 18

wasm:            ## Compile the simulator to WebAssembly, into web/pkg
	wasm-pack build simulator --target web --out-dir ../web/pkg --out-name simulator --no-typescript

serve: wasm      ## Build, and open it on http://localhost:8080/
	python3 -m http.server 8080 --bind localhost --directory web

test:            ## Run all tests
	cargo test

check-openpubkey: ## Let OpenPubkey verify the proofs in our test vectors (needs Go)
	cd tools/openpubkey-check && go run . check < ../../protocol/vectors/handshake.json

.PHONY: help wasm serve test check-openpubkey
