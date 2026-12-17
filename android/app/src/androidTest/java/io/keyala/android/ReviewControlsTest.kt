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

    @Test fun cancelStopAllWithEmptyAppsDoesNotRevoke() {
        var sent = 0
        ui.setContent {
            MaterialTheme {
                Column {
                    StopAccessButton(true) { sent++ }
                    EmptyHome(R.string.shell_empty_apps, R.drawable.spot_apps)
                }
            }
        }
        repeat(2) {
            ui.onNodeWithContentDescription(context.getString(R.string.stop_all)).performClick()
            ui.onNodeWithText(context.getString(R.string.cancel)).performTouchInput { click() }
            ui.onNodeWithText(context.getString(R.string.stop_all_hint)).assertDoesNotExist()
            ui.onNodeWithText(context.getString(R.string.shell_empty_apps)).assertIsDisplayed()
        }
        ui.runOnIdle { org.junit.Assert.assertEquals(0, sent) }
    }

    @Test fun trustReflectsDailyAlertWithoutSubmitting() {
        val item = json("grant_kind" to "app", "estimated_usd" to "0.01")
        ui.setContent {
            MaterialTheme {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    ReviewControls(item.reviewModes(), item, true, true, rememberReviewDraft()) { _, _ -> error("Unexpected submission") }
                }
            }
        }
        ui.onNodeWithText(context.getString(R.string.flow_trust)).performScrollTo().performClick()
        val field = ui.onNode(hasSetTextAction())
        for (amount in listOf("1.25", "0.50")) {
            field.performTextReplacement(amount)
            ui.onNodeWithText(context.getString(R.string.flow_trusted, "$" + amount)).performScrollTo().assertIsDisplayed().assertIsEnabled()
        }
        for (invalid in listOf("-1", "0", "")) {
            field.performTextReplacement(invalid)
            ui.onNodeWithText(context.getString(R.string.allow)).assertIsNotEnabled()
        }
    }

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
