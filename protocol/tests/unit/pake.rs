//! CPace, against the numbers of its specification.

use super::*;

fn unhex<const N: usize>(text: &str) -> [u8; N] {
    hex::decode(text).unwrap().try_into().unwrap()
}

/// Appendix B.3 of draft-irtf-cfrg-cpace-21.
#[test]
fn test_vectors_from_the_specification() {
    let sid: [u8; 16] = unhex("7e4b4791d6a8ef019b936c79fb7f2c57");
    let start = starting_point(b"Password", b"\x0bA_initiator\x0bB_responder", &sid);
    assert_eq!(
        start.compress().to_bytes(),
        unhex("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56")
    );

    let a = "da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08";
    let b = "d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d";
    let a = KeyShare::from_scalar(&start, Scalar::from_bytes_mod_order(unhex(a)));
    let b = KeyShare::from_scalar(&start, Scalar::from_bytes_mod_order(unhex(b)));
    assert_eq!(a.public, unhex("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157"));
    assert_eq!(b.public, unhex("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258"));

    let point = unhex("80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f");
    let theirs = CompressedRistretto(b.public).decompress().unwrap();
    assert_eq!((theirs * a.private).compress().to_bytes(), point);
    assert_eq!(
        session_key(&sid, &point, (&a.public, b"ADa"), (&b.public, b"ADb")),
        unhex::<64>(
            "b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dcae7b35cd\
             2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c3fa2068af7900447"
        )
    );
}

#[test]
fn useless_shares_are_refused() {
    let start = starting_point(b"secret", b"", b"");
    let mine = KeyShare::from_scalar(&start, Scalar::from(5u32));
    let nothing = [0; 32]; // the identity: anything times nothing is nothing
    let not_a_point = [0xff; 32];
    assert!(mine.agree(Role::Boss, &nothing, b"").is_none());
    assert!(mine.agree(Role::Boss, &not_a_point, b"").is_none());
}
