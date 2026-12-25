// Checks our GQ code against OpenPubkey, the Go implementation it has to be compatible with.
//
//	go run . make  > ../../protocol/vectors/openpubkey.json   let OpenPubkey make a proof, for our tests to verify
//	go run . check < ../../protocol/vectors/handshake.json    let OpenPubkey verify the proofs we made
package main

import (
	"crypto"
	"crypto/rand"
	"crypto/rsa"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"math/big"
	"os"

	"github.com/openpubkey/openpubkey/gq"
)

var b64 = base64.RawURLEncoding

func must[T any](value T, err error) T {
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	return value
}

func makeProof() {
	key := must(rsa.GenerateKey(rand.Reader, 2048))
	signedText := b64.EncodeToString([]byte(`{"alg":"RS256","kid":"made-by-go","typ":"JWT"}`)) + "." +
		b64.EncodeToString([]byte(`{"sub":"CHARACTER:EVE:90000001","name":"Go Pher"}`))
	hash := sha256.Sum256([]byte(signedText))
	signature := must(rsa.SignPKCS1v15(rand.Reader, key, crypto.SHA256, hash[:]))
	proof := must(gq.GQ256SignJWT(&key.PublicKey, []byte(signedText+"."+b64.EncodeToString(signature)),
		gq.WithExtraClaim("eve_proof_session", "some-session"), gq.WithExtraClaim("eve_proof_role", "boss")))

	out := json.NewEncoder(os.Stdout)
	out.SetIndent("", "  ")
	must(0, out.Encode(map[string]string{
		"n":     b64.EncodeToString(key.N.Bytes()),
		"proof": string(proof),
	}))
}

func checkProofs() {
	var vectors struct {
		N           string `json:"n"`
		BossProof   string `json:"boss_proof"`
		MemberProof string `json:"member_proof"`
	}
	must(0, json.NewDecoder(os.Stdin).Decode(&vectors))
	key := &rsa.PublicKey{N: new(big.Int).SetBytes(must(b64.DecodeString(vectors.N))), E: 65537}
	for name, proof := range map[string]string{"boss": vectors.BossProof, "member": vectors.MemberProof} {
		if !must(gq.GQ256VerifyJWT(key, []byte(proof))) {
			fmt.Fprintf(os.Stderr, "OpenPubkey REJECTS our %s proof\n", name)
			os.Exit(1)
		}
		fmt.Printf("OpenPubkey accepts our %s proof\n", name)
	}
}

func main() {
	switch {
	case len(os.Args) == 2 && os.Args[1] == "make":
		makeProof()
	case len(os.Args) == 2 && os.Args[1] == "check":
		checkProofs()
	default:
		fmt.Fprintln(os.Stderr, "usage: go run . make|check")
		os.Exit(2)
	}
}
