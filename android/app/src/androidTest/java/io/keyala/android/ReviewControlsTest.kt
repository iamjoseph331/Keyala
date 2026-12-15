package io.keyala.android

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.Density
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Rule
import org.junit.Test

class ReviewControlsTest {
    @get:Rule val ui = createComposeRule()
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun nextCallsSurvivesRestorationAndLargeText() {
        val restore = StateRestorationTester(ui)
        val item = json("grant_kind" to "app")
        restore.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 2f)) {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        ReviewControls(item.reviewModes(), item, true, true, rememberReviewDraft()) { _, _ -> }
                    }
                }
            }
        }
        ui.onNodeWithText(context.getString(R.string.flow_next)).performScrollTo().performClick()
        ui.onNodeWithContentDescription(context.getString(R.string.flow_more)).performScrollTo().performClick()
        restore.emulateSavedInstanceStateRestore()
        ui.onNodeWithText(context.getString(R.string.flow_calls, 6)).performScrollTo().assertIsDisplayed().assertIsEnabled()
    }
}
