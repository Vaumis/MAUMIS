//! Experimental authentication boundary; no cryptographic verifier is built in.
//! Only host-provisioned, reviewed verifiers may be used in a secure deployment.
use crate::{
    anchored_gateway::{AnchoredError, AnchoredGateway, TrustedAnchor},
    generation_gateway::PublishedAdmission,
    message::{identifier, Envelope},
    session::State,
    stored_gateway::AdmissionError,
    transport::MAX_FRAME,
};
use std::{fmt, io, time::Duration};

pub const MAX_PROOF: usize = 8192;
const DOMAIN: &[u8] = b"MAUMIS-AUTH-V1\0";

/// Host-chosen tenant, unique session and gateway audience. The host MUST bind
/// this scope to the privately provisioned storage/anchor and verifier.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthenticationScope {
    tenant: String,
    session: String,
    audience: String,
}
impl AuthenticationScope {
    pub fn new(tenant: &str, session: &str, audience: &str) -> Result<Self, &'static str> {
        if ![tenant, session, audience].iter().all(|s| identifier(s)) {
            return Err("invalid authentication scope");
        }
        Ok(Self { tenant: tenant.into(), session: session.into(), audience: audience.into() })
    }
    pub fn tenant(&self) -> &str { &self.tenant }
    pub fn session(&self) -> &str { &self.session }
    pub fn audience(&self) -> &str { &self.audience }
}

/// Exact versioned authenticated bytes; this is a transcript, NOT a signature.
/// No normalization, re-encoding or omission of envelope fields before verification.
pub fn authentication_transcript(scope: &AuthenticationScope, wire: &[u8]) -> Result<Vec<u8>, &'static str> {
    if !(18..=MAX_FRAME).contains(&wire.len()) { return Err("envelope size"); }
    let mut bytes = Vec::with_capacity(DOMAIN.len() + 3 * (2 + 128) + 4 + wire.len());
    bytes.extend_from_slice(DOMAIN);
    for field in [&scope.tenant, &scope.session, &scope.audience] {
        bytes.extend_from_slice(&(field.len() as u16).to_be_bytes());
        bytes.extend_from_slice(field.as_bytes());
    }
    bytes.extend_from_slice(&(wire.len() as u32).to_be_bytes());
    bytes.extend_from_slice(wire);
    Ok(bytes)
}

/// Produced ONLY by a trusted verifier after successful proof validation.
/// Constructors are available to host implementations, not a network parser.
pub struct VerifiedPeer {
    scope: AuthenticationScope,
    principal: String,
}
impl VerifiedPeer {
    pub fn new(scope: AuthenticationScope, principal: &str) -> Result<Self, &'static str> {
        if !identifier(principal) { return Err("invalid verified principal"); }
        Ok(Self { scope, principal: principal.into() })
    }
}

/// Host-controlled authentication mechanism. MUST verify the entire transcript
/// using reviewed crypto/credentials, validate current key authorization and bind
/// the independently determined principal and scope. Do not trust claimed sender,
/// accept unsigned proofs, or use model-controlled key lookup. Backend owns deadlines,
/// concurrency and verification resource bounds. This trait is not itself crypto.
pub trait PeerVerifier {
    fn verify(&mut self, transcript: &[u8], proof: &[u8]) -> io::Result<VerifiedPeer>;
}

#[derive(Debug)]
pub enum AuthenticationError {
    Input(&'static str),
    ProofRejected,
    ScopeMismatch,
    SenderMismatch,
    Admission(AnchoredError),
    Halted,
}
impl fmt::Display for AuthenticationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // No backend error contents or untrusted proof bytes in reports.
        match self {
            Self::Input(e) => write!(f, "invalid authenticated input: {e}"),
            Self::ProofRejected | Self::ScopeMismatch | Self::SenderMismatch => f.write_str("authentication rejected"),
            Self::Admission(e) => write!(f, "{e}"),
            Self::Halted => f.write_str("session reconciliation required"),
        }
    }
}
impl std::error::Error for AuthenticationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self { Self::Admission(e) => Some(e), _ => None }
    }
}

/// No unauthenticated message admission API and no exposed mutable inner gateway.
/// The host must not expose the lower-level gateway as another transport route.
pub struct AuthenticatedGateway<A: TrustedAnchor, V: PeerVerifier> {
    inner: AnchoredGateway<A>,
    scope: AuthenticationScope,
    verifier: V,
}
impl<A: TrustedAnchor, V: PeerVerifier> AuthenticatedGateway<A, V> {
    pub fn new(inner: AnchoredGateway<A>, scope: AuthenticationScope, verifier: V) -> Self {
        Self { inner, scope, verifier }
    }
    pub fn is_halted(&self) -> bool { self.inner.is_halted() }
    pub fn generation(&self) -> Result<u16, AdmissionError> { self.inner.generation() }
    pub fn state(&self, id: &str) -> Result<Option<State>, AdmissionError> { self.inner.state(id) }
    pub fn grant(&mut self, sender: String, recipient: String, tasks: u32) -> Result<(), AdmissionError> {
        self.inner.grant(sender, recipient, tasks)
    }
    pub fn grant_for(&mut self, sender: String, recipient: String, tasks: u32, ttl: Duration) -> Result<(), AdmissionError> {
        self.inner.grant_for(sender, recipient, tasks, ttl)
    }
    pub fn revoke(&mut self, sender: &str, recipient: &str) -> Result<bool, AdmissionError> { self.inner.revoke(sender, recipient) }

    /// Accept the exact encoded envelope (without stream length prefix) and opaque
    /// proof. No caller-supplied principal. Only verified identity reaches admission.
    pub fn accept(&mut self, wire: &[u8], proof: &[u8]) -> Result<PublishedAdmission, AuthenticationError> {
        if self.is_halted() { return Err(AuthenticationError::Halted); }
        if proof.is_empty() || proof.len() > MAX_PROOF { return Err(AuthenticationError::Input("proof size")); }
        let transcript = authentication_transcript(&self.scope, wire).map_err(AuthenticationError::Input)?;
        let peer = self.verifier.verify(&transcript, proof).map_err(|_| AuthenticationError::ProofRejected)?;
        if peer.scope != self.scope { return Err(AuthenticationError::ScopeMismatch); }
        let envelope = Envelope::decode(wire).map_err(AuthenticationError::Input)?;
        if peer.principal != envelope.sender { return Err(AuthenticationError::SenderMismatch); }
        self.inner.accept(&peer.principal, &envelope).map_err(AuthenticationError::Admission)
    }
}
