package dev.vpay.tauri.checkout

import org.junit.Assert.assertEquals
import org.junit.Test

/** What the sheet clears at the bottom: only the part of the keyboard and the bar that reaches into it. */
class BottomClearanceTest {
  @Test fun a_host_that_runs_under_the_keyboard_is_lifted_by_all_of_it() {
    assertEquals(BottomClearance(lift = 600, inside = 0), bottomClearance(ime = 600, navigationBar = 96, gap = 0))
  }

  @Test fun a_host_already_above_the_keyboard_is_not_lifted_again() {
    assertEquals(BottomClearance(lift = 0, inside = 0), bottomClearance(ime = 600, navigationBar = 96, gap = 600))
  }

  @Test fun a_host_part_way_above_the_keyboard_is_lifted_by_what_is_left() {
    assertEquals(BottomClearance(lift = 200, inside = 0), bottomClearance(ime = 600, navigationBar = 96, gap = 400))
  }

  @Test fun without_a_keyboard_the_navigation_bar_is_the_pages_own_padding() {
    assertEquals(BottomClearance(lift = 0, inside = 96), bottomClearance(ime = 0, navigationBar = 96, gap = 0))
    assertEquals(BottomClearance(lift = 0, inside = 0), bottomClearance(ime = 0, navigationBar = 96, gap = 96))
    assertEquals(BottomClearance(lift = 0, inside = 46), bottomClearance(ime = 0, navigationBar = 96, gap = 50))
  }

  @Test fun a_keyboard_shorter_than_the_bar_leaves_the_rest_of_the_bar_inside() {
    assertEquals(BottomClearance(lift = 40, inside = 56), bottomClearance(ime = 40, navigationBar = 96, gap = 0))
  }

  @Test fun a_gap_larger_than_everything_clears_nothing() {
    assertEquals(BottomClearance(0, 0), bottomClearance(ime = 600, navigationBar = 96, gap = 5000))
  }
}
