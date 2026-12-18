// Never fall back to writing bearer tokens to the plaintext profile.
#[cfg(windows)]
mod windows;

#[derive(Clone, Copy)]
pub enum Session {
    Personal,
    Drive,
    Team,
}

impl Session {
    #[cfg(windows)]
    fn name(self) -> &'static str {
        match self {
            Self::Drive => "Siponik.Sputnik/notes-drive",
            Self::Personal => "Siponik.Sputnik/personal-beta",
            Self::Team if super::d1::enabled() => "Siponik.Sputnik/team-beta/d1",
            Self::Team => "Siponik.Sputnik/team-beta/google",
        }
    }

    pub fn save(self, account: &str, token: &str) {
        #[cfg(windows)]
        {
            // Bound offline restoration to the server's seven-day session.
            let expires = match self {
                Self::Drive => i64::MAX, // OAuth refresh token, revoked by Google.
                _ => chrono::Utc::now().timestamp() + 7 * 86400,
            };
            let bytes = serde_json::to_vec(&(account, token, expires)).unwrap();
            if !windows::save(self.name(), bytes) {
                self.clear();
                super::store::log("session", "Windows не сохранила сеанс");
            }
        }
        #[cfg(not(windows))]
        let _ = (account, token);
    }

    pub fn load(self) -> Option<(String, String)> {
        #[cfg(windows)]
        {
            let data = windows::load(self.name())?;
            let (id, token, expires): (String, String, i64) = serde_json::from_slice(&data).ok()?;
            if chrono::Utc::now().timestamp() >= expires {
                self.clear();
                return None;
            }
            return (!id.is_empty() && !token.is_empty()).then_some((id, token));
        }
        #[cfg(not(windows))]
        None
    }

    pub fn clear(self) {
        #[cfg(windows)]
        windows::delete(self.name());
    }
}
