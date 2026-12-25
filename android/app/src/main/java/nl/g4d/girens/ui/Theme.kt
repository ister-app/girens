package nl.g4d.girens.ui

import android.app.UiModeManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.RowScope
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBarColors
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import nl.g4d.girens.AppearancePrefs

// The yellow of the armchair in the icon, and what goes with it.
private val Yellow = Color(0xFFE9C320)
private val OnYellow = Color(0xFF241A00)

private val Light = lightColorScheme(
    // Yellow does not read on a light page: what is written or drawn in
    // the main colour is a dark gold, what is filled with it is yellow.
    primary = Color(0xFF7A5F00),
    onPrimary = Color.White,
    primaryContainer = Yellow,
    onPrimaryContainer = OnYellow,
    inversePrimary = Yellow,
    secondary = Color(0xFF6A5D2F),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFF8E7A0),
    onSecondaryContainer = Color(0xFF221B00),
    tertiary = Color(0xFF486548),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFC9EBC6),
    onTertiaryContainer = Color(0xFF042109),
    background = Color(0xFFFFFBF3),
    onBackground = Color(0xFF1E1B13),
    surface = Color(0xFFFFFBF3),
    onSurface = Color(0xFF1E1B13),
    surfaceVariant = Color(0xFFEBE2CC),
    onSurfaceVariant = Color(0xFF4C4634),
    surfaceTint = Color(0xFF7A5F00),
    outline = Color(0xFF7E7661),
    outlineVariant = Color(0xFFCFC6B0),
    surfaceDim = Color(0xFFE0D9CC),
    surfaceBright = Color(0xFFFFFBF3),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color(0xFFFAF3E5),
    surfaceContainer = Color(0xFFF4EDDF),
    surfaceContainerHigh = Color(0xFFEEE8DA),
    surfaceContainerHighest = Color(0xFFE9E2D4),
)

private val Dark = darkColorScheme(
    primary = Yellow,
    onPrimary = OnYellow,
    primaryContainer = Yellow,
    onPrimaryContainer = OnYellow,
    inversePrimary = Color(0xFF7A5F00),
    secondary = Color(0xFFD6C68E),
    onSecondary = Color(0xFF393005),
    secondaryContainer = Color(0xFF51461A),
    onSecondaryContainer = Color(0xFFF8E7A0),
    tertiary = Color(0xFFAECFAB),
    onTertiary = Color(0xFF1A361D),
    tertiaryContainer = Color(0xFF304D32),
    onTertiaryContainer = Color(0xFFC9EBC6),
    background = Color(0xFF15130C),
    onBackground = Color(0xFFE9E2D4),
    surface = Color(0xFF15130C),
    onSurface = Color(0xFFE9E2D4),
    surfaceVariant = Color(0xFF4C4634),
    onSurfaceVariant = Color(0xFFCFC6B0),
    surfaceTint = Yellow,
    outline = Color(0xFF98907C),
    outlineVariant = Color(0xFF4C4634),
    surfaceDim = Color(0xFF15130C),
    surfaceBright = Color(0xFF3C3930),
    surfaceContainerLowest = Color(0xFF100E07),
    surfaceContainerLow = Color(0xFF1E1B13),
    surfaceContainer = Color(0xFF222017),
    surfaceContainerHigh = Color(0xFF2D2A21),
    surfaceContainerHighest = Color(0xFF38352B),
)

/** Whether this device is a television: worked with a remote, watched from a couch. */
fun Context.isTelevision(): Boolean {
    val mode = getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
    return mode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
}

/** Whether the app shows on a television. */
val LocalTv = staticCompositionLocalOf { false }

/**
 * The colours of Girens, or those Android takes from the wallpaper when the
 * user wants that; light or dark as the system is. A television is dark.
 */
@Composable
fun GirensTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val tv = remember { context.isTelevision() }
    val dark = tv || isSystemInDarkTheme()
    val colours = if (Build.VERSION.SDK_INT >= 31 && AppearancePrefs.dynamicColours && !tv) {
        if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else {
        if (dark) Dark else Light
    }
    CompositionLocalProvider(LocalTv provides tv) {
        MaterialTheme(colorScheme = colours) {
            if (tv) CompositionLocalProvider(LocalRippleConfiguration provides TvRipple, content = content) else content()
        }
    }
}

/**
 * The colours of the bar over a page: on a television the picture behind
 * the pages shows through it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun barColours(): TopAppBarColors = if (LocalTv.current) {
    TopAppBarDefaults.topAppBarColors(containerColor = Color.Transparent, scrolledContainerColor = Color.Transparent)
} else {
    TopAppBarDefaults.topAppBarColors()
}

/** The button for what a page is mainly for, in the main colour. */
@Composable
fun MainButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    Button(
        onClick,
        modifier.tvFirst(),
        enabled = enabled,
        colors = ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        ),
        content = content,
    )
}
