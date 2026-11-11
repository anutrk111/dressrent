import '../global.css';
import { Tabs } from 'expo-router';
import { cssInterop } from 'nativewind';
import { View } from 'react-native';

const StyledView = cssInterop(View, { className: 'style' });

export default function Layout() {
  return (
    <StyledView className="flex-1 bg-background">
      <Tabs><Tabs.Screen name="index" options={{title:'Customer'}} /><Tabs.Screen name="owner" options={{title:'Owner'}} /><Tabs.Screen name="boutique" options={{title:'Boutique'}} /><Tabs.Screen name="staff" options={{title:'Staff'}} /></Tabs>
    </StyledView>
  );
}
