package dev.vpay.tauri.checkout

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** What the host app shows behind the sheet in the mockups, before the sheet's own scrim. */
internal val BACKDROP = Color(0xFF11160F)

/** The mockups' stand-in for the system keypad: Robolectric has no keyboard. */
@Composable
internal fun Keypad(modifier: Modifier, height: Dp) {
  val keys = listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", "⌫")
  Column(
    modifier
      .fillMaxWidth()
      .height(height)
      .background(Color(0xFF0A0D09))
      .padding(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 28.dp),
    verticalArrangement = Arrangement.spacedBy(8.dp),
  ) {
    keys.chunked(3).forEach { row ->
      Row(Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        row.forEach { k ->
          Box(
            Modifier.weight(1f).fillMaxSize().clip(RoundedCornerShape(12.dp)).background(Color(0xFF1E241B)),
            contentAlignment = Alignment.Center,
          ) {
            Text(k, style = TextStyle(fontSize = 22.sp), color = Color(0xFFB9C1B1))
          }
        }
      }
    }
  }
}
