package com.vibedeck.desktop

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

private const val PREFS = "vibedeck_language"
private const val LANGUAGE = "language"

/**
 * The language chosen in the app, which is not the system's. It is kept here because the notifications are also
 * written with the interface gone: during downloads, and by the new version right after an update.
 */
object AppLanguage {
  fun save(context: Context, language: String) {
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(LANGUAGE, language).apply()
  }

  /** A context whose strings come in the app's language. Portuguese until the app says otherwise, as the app does. */
  fun text(context: Context): Context {
    val language = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(LANGUAGE, null) ?: "pt-BR"
    val configuration = Configuration(context.resources.configuration)
    configuration.setLocale(Locale.forLanguageTag(language))
    return context.createConfigurationContext(configuration)
  }
}
