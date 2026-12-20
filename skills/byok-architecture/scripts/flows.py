"""Offline illustrations of custody and consent. No SDK, network or credentials."""

import unittest


class Flows(unittest.TestCase):
    def setUp(self):
        self.user_key = object()
        self.provider_calls = []

    def provider(self, credential, text):
        self.assertIs(credential, self.user_key)
        self.provider_calls.append(text)
        return "sample answer"

    def test_browser_page_can_read_key(self):
        page = {"input": self.user_key}
        self.assertIs(page["input"], self.user_key)
        self.provider(page["input"], "personal draft")

    def test_backend_tenant_isolation(self):
        vault = {"owner": self.user_key}

        def worker(authenticated_tenant):
            return self.provider(vault[authenticated_tenant], "nightly report")

        with self.assertRaises(KeyError):
            worker("other")
        self.assertEqual(self.provider_calls, [])
        self.assertEqual(worker("owner"), "sample answer")

    def test_keyala_style_per_call_review(self):
        grant = object()
        proxy = {grant: self.user_key}
        pending = {1: "draft", 2: "private", 3: "revoked"}

        def review(request_id, decision):
            text = pending.pop(request_id)
            if decision != "approve" or grant not in proxy:
                return "blocked"
            return self.provider(proxy[grant], text)

        self.assertIsNot(grant, self.user_key)
        self.assertEqual(self.provider_calls, [])
        self.assertEqual(review(2, "deny"), "blocked")
        self.assertEqual(review(1, "approve"), "sample answer")
        with self.assertRaises(KeyError):
            review(1, "approve")
        del proxy[grant]
        self.assertEqual(review(3, "approve"), "blocked")
        self.assertEqual(self.provider_calls, ["draft"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
