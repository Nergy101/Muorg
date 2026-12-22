package nl.muorg.android.data.repository

import io.mockk.coEvery
import io.mockk.mockk
import kotlinx.coroutines.test.runTest
import nl.muorg.android.data.api.schema.MuorgApi
import nl.muorg.android.data.api.schema.TrackLyrics
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import retrofit2.Response

class LibraryRepositoryLyricsTest {

    private fun repository(configure: MuorgApi.() -> Unit): LibraryRepository {
        val api = mockk<MuorgApi>()
        api.configure()
        return LibraryRepository(api, mockk(relaxed = true))
    }

    @Test
    fun `missing lyrics are null instead of a failure`() = runTest {
        val repository = repository {
            coEvery { getLyrics(7) } returns Response.error(
                404,
                "".toResponseBody(),
            )
        }

        assertNull(repository.getTrackLyrics(7).getOrThrow())
    }

    @Test
    fun `returns the stored lyrics and sync format`() = runTest {
        val expected = TrackLyrics(
            lyrics = "[00:01]Hello",
            syncFormat = "lrc",
            trackId = 7,
        )
        val repository = repository {
            coEvery { getLyrics(7) } returns Response.success(expected)
        }

        assertEquals(expected, repository.getTrackLyrics(7).getOrThrow())
    }
}
