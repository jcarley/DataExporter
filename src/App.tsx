import { Route, Routes } from "react-router";
import AppLayout from "./layouts/AppLayout";
import RefreshPage from "./pages/RefreshPage";

export default function App() {
  return (
    <Routes>
      <Route element={<AppLayout />}>
        <Route index element={<RefreshPage />} />
      </Route>
    </Routes>
  );
}
