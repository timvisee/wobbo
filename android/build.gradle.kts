plugins {
    alias(libs.plugins.android) apply false
    // Android brings its own, this decides which version that is.
    alias(libs.plugins.kotlin) apply false
    alias(libs.plugins.compose) apply false
    alias(libs.plugins.serialization) apply false
}
