pub const INTERNAL: &str = "internal_error";
pub const UNKNOWN: &str = "unknown_error";

pub mod validation {
    pub const NAME_REQUIRED: &str = "validation_camera_name_required";
    pub const NAME_TOO_LONG: &str = "validation_camera_name_too_long";
    pub const NAME_INVALID: &str = "validation_camera_name_invalid";
}

pub mod camera {
    pub const NOT_FOUND: &str = "camera_not_found";
}

pub mod setup {
    pub const USE_PROFILES: &str = "setup_use_profiles";
    pub const ALIAS_INVALID: &str = "setup_alias_invalid";
    pub const ALIAS_DUPLICATE: &str = "setup_alias_duplicate";
    pub const PORT_INVALID: &str = "setup_port_invalid";
    pub const GATEWAY_UNAVAILABLE: &str = "setup_gateway_unavailable";
    pub const BOARD_NAME_INVALID: &str = "setup_board_name_invalid";
    pub const BOARD_NAME_DUPLICATE: &str = "setup_board_name_duplicate";
    pub const BOARD_NOT_FOUND: &str = "setup_board_not_found";
    pub const CAMERA_UNVERIFIED: &str = "setup_camera_unverified";
}

pub mod api {
    pub const INVALID_ID: &str = "api_invalid_camera_id";
    pub const INVALID_BODY: &str = "api_invalid_body";
    pub const BODY_TOO_LARGE: &str = "api_body_too_large";
    pub const JSON_REQUIRED: &str = "api_json_required";
    pub const NOT_FOUND: &str = "api_not_found";
    pub const METHOD_NOT_ALLOWED: &str = "api_method_not_allowed";
    pub const FORBIDDEN: &str = "api_forbidden";
}

pub mod preview {
    pub const DISABLED: &str = "preview_disabled";
    pub const UNAVAILABLE: &str = "preview_unavailable";
    pub const SOURCE_TIMEOUT: &str = "preview_source_timeout";
    pub const RANGE_INVALID: &str = "preview_range_invalid";
}

pub mod client {
    pub const NETWORK: &str = "client_network_error";
    pub const PREVIEW_PLAYBACK: &str = "client_preview_playback";
    pub const PREVIEW_STALLED: &str = "client_preview_stalled";
    pub const TIMEOUT: &str = "client_timeout";
    pub const ABORTED: &str = "client_aborted";
    pub const MALFORMED_RESPONSE: &str = "client_malformed_response";
    pub const INTERNAL: &str = "client_internal_error";
}
