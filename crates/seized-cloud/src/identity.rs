//! Signing the program in and what the signed-in person may use (ADR-0301, ADR-0322; spec
//! CLD-003, CLD-006, CLD-007, UI-026). The secret of a sign-in is the token of the client.

use seized_core::cloud_accounts::{
    Choose, Code, Device, Entrance, NewDevice, Notice, Session, Settings, SignIn, SignedIn, Step,
    Tile,
};
use seized_core::usage::{self, Report};
use serde_json::json;

use crate::Client;

impl Client {
    /// The same server with another token.
    pub fn with_token(&self, token: &str) -> Client {
        Client {
            token: token.trim().to_string(),
            ..self.clone()
        }
    }

    pub fn entrance(&self) -> Result<Entrance, String> {
        self.get("/identity/entrance")
    }

    /// Signs `program` in with a native account; with two factors, or several organizations,
    /// the session says what is still needed.
    pub fn sign_in(&self, email: &str, password: &str, program: &str) -> Result<SignedIn, String> {
        self.post(
            "/identity/sign-in",
            &SignIn {
                email: email.trim().into(),
                password: password.into(),
                program: Some(program.into()),
            },
        )
    }

    /// The second factor of this client's sign-in, or a recovery code.
    pub fn sign_in_code(&self, code: &str) -> Result<Session, String> {
        self.post(
            "/identity/sign-in/code",
            &Code {
                code: code.trim().into(),
            },
        )
    }

    /// Starts signing `program` in through the browser.
    pub fn start_device(&self, program: &str) -> Result<Device, String> {
        self.post(
            "/identity/devices",
            &NewDevice {
                name: program.into(),
            },
        )
    }

    /// The sign-in the person allowed in the browser; none while they have not.
    pub fn poll_device(&self, d: &Device) -> Result<Option<SignedIn>, String> {
        let body = serde_json::to_vec(&json!({ "secret": d.secret })).map_err(|e| e.to_string())?;
        let answer =
            self.transport
                .send("POST", "/identity/devices/poll", &self.token, Some(body))?;
        if answer.0 == 202 {
            return Ok(None);
        }
        Self::answer(answer).map(Some)
    }

    /// How far this client's sign-in is, and who it is.
    pub fn session(&self) -> Result<Session, String> {
        self.get("/identity")
    }

    /// Works in `organization` from now on.
    pub fn choose_organization(&self, organization: &str) -> Result<Session, String> {
        self.post(
            "/identity/organization",
            &Choose {
                organization: organization.into(),
            },
        )
    }

    pub fn sign_out(&self) -> Result<(), String> {
        Self::done(
            self.transport
                .send("POST", "/identity/sign-out", &self.token, None)?,
        )
    }

    /// The person's settings on the server.
    pub fn put_settings(&self, s: &Settings) -> Result<(), String> {
        let body = serde_json::to_vec(s).map_err(|e| e.to_string())?;
        Self::done(
            self.transport
                .send("PUT", "/identity/settings", &self.token, Some(body))?,
        )
    }

    /// The services the member's roles open.
    pub fn tiles(&self) -> Result<Vec<Tile>, String> {
        self.get("/organization/tiles")
    }

    pub fn notices(&self) -> Result<Vec<Notice>, String> {
        self.get("/notices")
    }

    /// Marks all notices read.
    pub fn read_notices(&self) -> Result<(), String> {
        Self::done(
            self.transport
                .send("POST", "/notices/read", &self.token, None)?,
        )
    }

    /// Sends report `r` of the improvement program, which says nothing about who sends it: not
    /// even the token goes along.
    pub fn send_usage(&self, r: &Report) -> Result<(), String> {
        r.check()?;
        let body = serde_json::to_vec(r).map_err(|e| e.to_string())?;
        Self::done(self.transport.send("POST", usage::PATH, "", Some(body))?)
    }
}

/// What a person has to do before [`Step::Ready`], in words; none when the program asks for it
/// itself.
pub fn browser_step(step: Step) -> Option<&'static str> {
    match step {
        Step::Enroll => Some(
            "The organization asks for two factors: set them up in the browser, then sign in again",
        ),
        Step::Directory => {
            Some("The organization takes directory accounts only: sign in in the browser")
        }
        Step::Code | Step::Choose | Step::Ready => None,
    }
}
