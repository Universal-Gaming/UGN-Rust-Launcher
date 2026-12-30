package com.ugnstudios.worlds;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;
import static com.ugnstudios.worlds.AndroidGameIdentity.*;

public class UgnLoginFlowTest {
    private static final String ID = "1234567890abcdef1234567890abcdef";
    private static final class Fixture implements Http {
        int calls, deny;
        boolean owned = true;
        public Response call(String url, JSONObject body, String bearer) throws Exception {
            int step = ++calls;
            if (deny == step) return new Response(403, new JSONObject());
            JSONObject data = new JSONObject();
            if (step <= 2) {
                assertNull(bearer);
                assertEquals(step == 1 ? XBL : XSTS, url);
                JSONObject properties = body.getJSONObject("Properties");
                if (step == 1) assertEquals("d=mock-microsoft", properties.getString("RpsTicket"));
                else assertEquals("mock-xbox", properties.getJSONArray("UserTokens").getString(0));
                data.put("Token", step == 1 ? "mock-xbox" : "mock-xsts");
                data.put("DisplayClaims", new JSONObject().put("xui",
                    new JSONArray().put(new JSONObject().put("uhs","12345"))));
            } else if (step == 3) {
                assertNull(bearer);
                assertEquals(MC + "/authentication/login_with_xbox", url);
                assertEquals("XBL3.0 x=12345;mock-xsts", body.getString("identityToken"));
                data.put("access_token","mock-minecraft").put("expires_in",3600);
            } else {
                assertEquals("mock-minecraft", bearer);
                assertNull(body);
                if (step == 4) {
                    assertEquals(MC + "/entitlements/mcstore", url);
                    JSONArray items = new JSONArray();
                    if (owned) items.put(new JSONObject().put("name","game_minecraft"));
                    data.put("items",items);
                } else {
                    assertEquals(5, step);
                    assertEquals(MC + "/minecraft/profile", url);
                    data.put("id",ID).put("name","UgnTester");
                }
            }
            return new Response(200,data);
        }
        Credential run() throws Exception {
            return login("mock-microsoft","test-owner",this,()->true,1000L,phase->{});
        }
    }

    @Test public void verifiedOwnerGetsProfile() throws Exception {
        Fixture fixture = new Fixture();
        Credential session = fixture.run();
        assertEquals(5,fixture.calls);
        assertEquals("UgnTester",session.name);
        assertEquals(ID,session.uuid.replace("-",""));
        assertEquals("test-owner",session.owner);
        assertTrue(session.usableAt(1001));
    }

    @Test public void refusalStopsAtCorrectService() {
        Problem[] expected = { Problem.APPROVAL, Problem.ENTITLEMENT_DENIED, Problem.PROFILE_DENIED };
        for (int step = 3; step <= 5; step++) {
            Fixture fixture = new Fixture();
            fixture.deny = step;
            Failure failure = assertThrows(Failure.class,fixture::run);
            assertEquals(expected[step-3],failure.problem);
            assertEquals(step,fixture.calls);
        }
    }

    @Test public void noOwnershipNeverRequestsProfile() {
        Fixture fixture = new Fixture();
        fixture.owned = false;
        assertEquals(Problem.OWNER,assertThrows(Failure.class,fixture::run).problem);
        assertEquals(4,fixture.calls);
    }
}
